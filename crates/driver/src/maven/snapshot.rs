#![cfg_attr(not(feature = "driver-all"), allow(dead_code))]

use elemental_core::http::{RequestBuilderExt, SwappableClient};
use elemental_schema::maven::{MavenMetadataBody, MavenMetadataVersion, MavenMetadataVersioning};

use crate::error::{Error, Result};

use super::{MavenCoordinate, validate_component};

#[derive(Debug, thiserror::Error)]
enum MavenXmlError {
    #[error("malformed XML: {0}")]
    Malformed(&'static str),
    #[error("invalid XML entity '&{0};'")]
    InvalidEntity(String),
    #[error("unexpected XML end tag </{0}>")]
    UnexpectedEndTag(String),
    #[error("unclosed XML tag <{0}>")]
    UnclosedTag(String),
    #[error("invalid integer '{value}' in <buildNumber>: {source}")]
    InvalidBuildNumber {
        value: String,
        #[source]
        source: std::num::ParseIntError,
    },
    #[error("missing required element '{0}' in Maven metadata")]
    MissingElement(&'static str),
}

#[derive(Debug)]
pub(crate) struct SnapshotMavenMetadata {
    version: String,
    versioning: SnapshotVersioning,
}

#[derive(Debug, Default)]
struct SnapshotVersioning {
    snapshot: Option<SnapshotVersion>,
    snapshot_versions: Vec<SnapshotArtifactVersion>,
}

#[derive(Debug)]
struct SnapshotVersion {
    timestamp: String,
    build_number: usize,
}

#[derive(Debug)]
struct SnapshotArtifactVersion {
    classifier: Option<String>,
    extension: String,
    value: String,
}

#[derive(Debug, Default)]
struct PartialSnapshotArtifact {
    classifier: Option<String>,
    extension: Option<String>,
    value: Option<String>,
}

impl PartialSnapshotArtifact {
    fn finish(self) -> std::result::Result<Option<SnapshotArtifactVersion>, MavenXmlError> {
        if self.classifier.is_none() && self.extension.is_none() && self.value.is_none() {
            return Ok(None);
        }

        let extension = self
            .extension
            .ok_or(MavenXmlError::MissingElement("<extension>"))?;
        let value = self.value.ok_or(MavenXmlError::MissingElement("<value>"))?;
        Ok(Some(SnapshotArtifactVersion {
            classifier: self.classifier,
            extension,
            value,
        }))
    }
}

fn matches_snapshot_artifact(
    coordinate: &MavenCoordinate,
    artifact: &SnapshotArtifactVersion,
) -> bool {
    artifact.extension.as_str() == coordinate.extension()
        && artifact.classifier.as_deref() == coordinate.classifier()
}

pub(crate) fn resolve_snapshot_version(
    coordinate: &MavenCoordinate,
    metadata: &SnapshotMavenMetadata,
) -> Result<String> {
    if let Some(artifact) = metadata
        .versioning
        .snapshot_versions
        .iter()
        .find(|artifact| matches_snapshot_artifact(coordinate, artifact))
    {
        validate_component(
            artifact.value.as_str(),
            "maven snapshot version",
            artifact.value.as_str(),
        )?;
        return Ok(artifact.value.clone());
    }

    if let Some(snapshot) = &metadata.versioning.snapshot
        && !metadata.version.is_empty()
    {
        validate_component(
            metadata.version.as_str(),
            "maven snapshot version",
            metadata.version.as_str(),
        )?;
        validate_component(
            snapshot.timestamp.as_str(),
            "maven snapshot timestamp",
            snapshot.timestamp.as_str(),
        )?;
        return Ok(format!(
            "{}-{}-{}",
            metadata.version, snapshot.timestamp, snapshot.build_number
        ));
    }

    Ok(coordinate.version().to_owned())
}

pub(crate) fn decode_snapshot_metadata(raw: &str, url: String) -> Result<SnapshotMavenMetadata> {
    decode_snapshot_metadata_xml(raw).map_err(|source| Error::DecodeMavenMetadata {
        source_label: "maven snapshot metadata".to_owned(),
        url,
        source: Box::new(source),
    })
}

pub async fn fetch_maven_metadata(
    client: &SwappableClient,
    url: String,
    source_label: &str,
) -> Result<MavenMetadataBody> {
    let raw = client.get(url.as_str()).send_text().await?;
    decode_maven_metadata(raw.as_str()).map_err(|source| Error::DecodeMavenMetadata {
        source_label: source_label.to_owned(),
        url,
        source: Box::new(source),
    })
}

fn decode_maven_metadata(raw: &str) -> std::result::Result<MavenMetadataBody, MavenXmlError> {
    let mut saw_versioning = false;
    let mut saw_versions = false;
    let mut versions = Vec::new();

    walk_xml(raw, |event| {
        if let XmlEvent::End(path, text) = event {
            let parts = path.iter().map(String::as_str).collect::<Vec<&str>>();
            match parts.as_slice() {
                ["metadata", "versioning"] => saw_versioning = true,
                ["metadata", "versioning", "versions"] => saw_versions = true,
                ["metadata", "versioning", "versions", "version"] => {
                    versions.push(text.to_owned());
                }
                _ => {}
            }
        }
        Ok(())
    })?;

    if !saw_versioning {
        return Err(MavenXmlError::MissingElement("<versioning>"));
    }
    if !saw_versions {
        return Err(MavenXmlError::MissingElement("<versions>"));
    }

    Ok(MavenMetadataBody {
        versioning: MavenMetadataVersioning {
            versions: MavenMetadataVersion { version: versions },
        },
    })
}

#[derive(Debug, Default)]
struct PendingSnapshot {
    timestamp: Option<String>,
    build_number: Option<usize>,
}

impl PendingSnapshot {
    fn finish(self) -> std::result::Result<SnapshotVersion, MavenXmlError> {
        Ok(SnapshotVersion {
            timestamp: self
                .timestamp
                .ok_or(MavenXmlError::MissingElement("<timestamp>"))?,
            build_number: self
                .build_number
                .ok_or(MavenXmlError::MissingElement("<buildNumber>"))?,
        })
    }
}

#[derive(Debug, Default)]
struct SnapshotParser {
    saw_versioning: bool,
    version: String,
    pending_snapshot: Option<PendingSnapshot>,
    snapshot: Option<SnapshotVersion>,
    current_artifact: Option<PartialSnapshotArtifact>,
    snapshot_versions: Vec<SnapshotArtifactVersion>,
}

impl SnapshotParser {
    fn handle(&mut self, event: XmlEvent<'_>) -> std::result::Result<(), MavenXmlError> {
        match event {
            XmlEvent::Start(path) => {
                let parts = path.iter().map(String::as_str).collect::<Vec<&str>>();
                self.on_start(parts.as_slice());
                Ok(())
            }
            XmlEvent::End(path, text) => {
                let parts = path.iter().map(String::as_str).collect::<Vec<&str>>();
                self.on_end(parts.as_slice(), text)
            }
        }
    }

    fn on_start(&mut self, parts: &[&str]) {
        match parts {
            ["metadata", "versioning", "snapshot"] => {
                self.pending_snapshot = Some(PendingSnapshot::default());
            }
            [
                "metadata",
                "versioning",
                "snapshotVersions",
                "snapshotVersion",
            ] => {
                self.current_artifact = Some(PartialSnapshotArtifact::default());
            }
            _ => {}
        }
    }

    fn on_end(&mut self, parts: &[&str], text: &str) -> std::result::Result<(), MavenXmlError> {
        match parts {
            ["metadata", "version"] => self.version = text.to_owned(),
            ["metadata", "versioning"] => self.saw_versioning = true,
            ["metadata", "versioning", "snapshot"] => {
                if let Some(pending) = self.pending_snapshot.take() {
                    self.snapshot = Some(pending.finish()?);
                }
            }
            ["metadata", "versioning", "snapshot", rest @ ..] => {
                self.on_snapshot_end(rest, text)?;
            }
            ["metadata", "versioning", "snapshotVersions", rest @ ..] => {
                self.on_artifact_end(rest, text)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn on_snapshot_end(
        &mut self,
        rest: &[&str],
        text: &str,
    ) -> std::result::Result<(), MavenXmlError> {
        let Some(pending) = &mut self.pending_snapshot else {
            return Ok(());
        };
        match rest {
            ["timestamp"] => pending.timestamp = Some(text.to_owned()),
            ["buildNumber"] => {
                let parsed =
                    text.parse::<usize>()
                        .map_err(|source| MavenXmlError::InvalidBuildNumber {
                            value: text.to_owned(),
                            source,
                        })?;
                pending.build_number = Some(parsed);
            }
            _ => {}
        }
        Ok(())
    }

    fn on_artifact_end(
        &mut self,
        rest: &[&str],
        text: &str,
    ) -> std::result::Result<(), MavenXmlError> {
        let field = match rest {
            ["snapshotVersion", field] | [field] if *field != "snapshotVersion" => field,
            [] | ["snapshotVersion"] => {
                if let Some(artifact) = self
                    .current_artifact
                    .take()
                    .and_then(|item| item.finish().transpose())
                {
                    self.snapshot_versions.push(artifact?);
                }
                return Ok(());
            }
            _ => return Ok(()),
        };

        let artifact = self.current_artifact.get_or_insert_with(Default::default);
        match *field {
            "classifier" => artifact.classifier = (!text.is_empty()).then(|| text.to_owned()),
            "extension" => artifact.extension = Some(text.to_owned()),
            "value" => artifact.value = Some(text.to_owned()),
            _ => {}
        }
        Ok(())
    }

    fn into_metadata(self) -> std::result::Result<SnapshotMavenMetadata, MavenXmlError> {
        if !self.saw_versioning {
            return Err(MavenXmlError::MissingElement("<versioning>"));
        }
        Ok(SnapshotMavenMetadata {
            version: self.version,
            versioning: SnapshotVersioning {
                snapshot: self.snapshot,
                snapshot_versions: self.snapshot_versions,
            },
        })
    }
}

fn decode_snapshot_metadata_xml(
    raw: &str,
) -> std::result::Result<SnapshotMavenMetadata, MavenXmlError> {
    let mut parser = SnapshotParser::default();
    walk_xml(raw, |event| parser.handle(event))?;
    parser.into_metadata()
}

enum XmlEvent<'a> {
    Start(&'a [String]),
    End(&'a [String], &'a str),
}

fn walk_xml(
    raw: &str,
    mut on_event: impl FnMut(XmlEvent<'_>) -> std::result::Result<(), MavenXmlError>,
) -> std::result::Result<(), MavenXmlError> {
    let mut rest = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut path = Vec::<String>::new();
    let mut text = String::new();

    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            append_unescaped(&mut text, rest)?;
            break;
        };

        if lt > 0 {
            append_unescaped(&mut text, &rest[..lt])?;
        }
        rest = &rest[lt..];

        if let Some(after) = rest.strip_prefix("<!--") {
            let end = after
                .find("-->")
                .ok_or(MavenXmlError::Malformed("unterminated XML comment"))?;
            rest = &after[end + 3..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("<![CDATA[") {
            let end = after
                .find("]]>")
                .ok_or(MavenXmlError::Malformed("unterminated CDATA section"))?;
            text.push_str(&after[..end]);
            rest = &after[end + 3..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("<?") {
            let end = after.find("?>").ok_or(MavenXmlError::Malformed(
                "unterminated processing instruction",
            ))?;
            rest = &after[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("<!") {
            let end = find_tag_end(after)?;
            rest = &after[end + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("</") {
            let end = after
                .find('>')
                .ok_or(MavenXmlError::Malformed("unterminated end tag"))?;
            let raw_name = after[..end].trim();
            if raw_name.is_empty() {
                return Err(MavenXmlError::Malformed("empty end tag"));
            }
            let tag = xml_local_name(raw_name);
            if path.last().is_none_or(|open| open.as_str() != tag) {
                return Err(MavenXmlError::UnexpectedEndTag(tag.to_owned()));
            }
            on_event(XmlEvent::End(&path, text.trim()))?;
            text.clear();
            path.pop();
            rest = &after[end + 1..];
            continue;
        }

        let after = &rest[1..];
        let end = find_tag_end(after)?;
        let inside = &after[..end];
        let self_closing = inside.trim_end().ends_with('/');
        let name_region = inside.trim_start();
        let name_end = name_region
            .find(|ch: char| ch.is_ascii_whitespace() || ch == '/')
            .unwrap_or(name_region.len());
        let raw_name = &name_region[..name_end];
        if raw_name.is_empty() {
            return Err(MavenXmlError::Malformed("empty start tag"));
        }

        path.push(xml_local_name(raw_name).to_owned());
        text.clear();
        on_event(XmlEvent::Start(&path))?;
        if self_closing {
            on_event(XmlEvent::End(&path, ""))?;
            path.pop();
        }
        rest = &after[end + 1..];
    }

    if let Some(open) = path.pop() {
        return Err(MavenXmlError::UnclosedTag(open));
    }

    Ok(())
}

fn find_tag_end(input: &str) -> std::result::Result<usize, MavenXmlError> {
    let mut quote: Option<u8> = None;
    for (index, byte) in input.bytes().enumerate() {
        match quote {
            Some(q) if byte == q => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Ok(index),
            None => {}
        }
    }
    Err(MavenXmlError::Malformed("unterminated tag"))
}

fn xml_local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

fn append_unescaped(out: &mut String, input: &str) -> std::result::Result<(), MavenXmlError> {
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after
            .find(';')
            .ok_or(MavenXmlError::Malformed("unterminated XML entity"))?;
        let entity = &after[..semi];
        match entity {
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "amp" => out.push('&'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let codepoint = if let Some(hex) = entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                {
                    u32::from_str_radix(hex, 16).ok()
                } else if let Some(dec) = entity.strip_prefix('#') {
                    dec.parse::<u32>().ok()
                } else {
                    None
                };
                let ch = codepoint
                    .and_then(char::from_u32)
                    .ok_or_else(|| MavenXmlError::InvalidEntity(entity.to_owned()))?;
                out.push(ch);
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_release_maven_metadata() {
        let xml = r#"
            <?xml version="1.0" encoding="UTF-8"?>
            <metadata>
              <groupId>net.neoforged</groupId>
              <artifactId>neoforge</artifactId>
              <versioning>
                <latest>21.1.72</latest>
                <release>21.1.72</release>
                <versions>
                  <version>21.1.70</version>
                  <version>21.1.71</version>
                  <version>21.1.72</version>
                </versions>
              </versioning>
            </metadata>
        "#;

        let parsed = decode_maven_metadata(xml).expect("valid release maven metadata");
        assert_eq!(
            parsed.versioning.versions.version,
            vec!["21.1.70", "21.1.71", "21.1.72"]
        );
    }

    #[test]
    fn resolves_snapshot_artifact_from_snapshot_versions() {
        let xml = r#"
            <metadata>
              <version>1.12.2-SNAPSHOT</version>
              <versioning>
                <snapshot>
                  <timestamp>20180509.180000</timestamp>
                  <buildNumber>4</buildNumber>
                </snapshot>
                <snapshotVersions>
                  <snapshotVersion>
                    <classifier>javadoc</classifier>
                    <extension>jar</extension>
                    <value>1.12.2-20180509.180000-4</value>
                  </snapshotVersion>
                  <snapshotVersion>
                    <extension>jar</extension>
                    <value>1.12.2-20180509.180000-4</value>
                  </snapshotVersion>
                </snapshotVersions>
              </versioning>
            </metadata>
        "#;

        let coord = MavenCoordinate::parse("com.mumfrey:liteloader:1.12.2-SNAPSHOT").unwrap();
        let metadata = decode_snapshot_metadata(xml, "https://example.invalid/meta.xml".to_owned())
            .expect("valid snapshot metadata");
        let resolved =
            resolve_snapshot_version(&coord, &metadata).expect("resolve snapshot version");
        assert_eq!(resolved, "1.12.2-20180509.180000-4");
    }

    #[test]
    fn resolves_snapshot_artifact_from_timestamp_fallback() {
        let xml = r#"
            <metadata>
              <version>1.12.2-SNAPSHOT</version>
              <versioning>
                <snapshot>
                  <timestamp>20190101.120000</timestamp>
                  <buildNumber>7</buildNumber>
                </snapshot>
              </versioning>
            </metadata>
        "#;

        let coord = MavenCoordinate::parse("com.mumfrey:liteloader:1.12.2-SNAPSHOT").unwrap();
        let metadata = decode_snapshot_metadata(xml, "https://example.invalid/meta.xml".to_owned())
            .expect("valid fallback snapshot metadata");
        let resolved =
            resolve_snapshot_version(&coord, &metadata).expect("resolve snapshot version");
        assert_eq!(resolved, "1.12.2-SNAPSHOT-20190101.120000-7");
    }

    #[test]
    fn rejects_malformed_or_non_metadata_xml() {
        assert!(decode_maven_metadata("<metadata></metadata>").is_err());
        assert!(matches!(
            decode_snapshot_metadata("<broken>", "https://example.invalid/meta.xml".to_owned()),
            Err(Error::DecodeMavenMetadata { .. })
        ));
        assert!(decode_maven_metadata("<metadata><versioning></metadata>").is_err());
    }

    #[test]
    fn handles_comments_cdata_namespaces_and_entities() {
        let xml = r#"
            <?xml version="1.0" encoding="UTF-8"?>
            <!-- comment with <ignored> -->
            <m:metadata xmlns:m="http://example.invalid/ns" attr="a>b">
              <m:versioning>
                <m:versions>
                  <m:version><![CDATA[1.0.0-alpha]]></m:version>
                  <m:version>1.0.0&amp;rc&#49;</m:version>
                </m:versions>
              </m:versioning>
            </m:metadata>
        "#;
        let parsed = decode_maven_metadata(xml).expect("valid xml with comments/cdata/ns/entities");
        assert_eq!(
            parsed.versioning.versions.version,
            vec!["1.0.0-alpha", "1.0.0&rc1"]
        );
    }
}
