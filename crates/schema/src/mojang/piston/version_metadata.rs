use std::{collections::HashMap, fmt};

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
    ser::SerializeMap,
};

use super::asset_index::PistonMetaAssetIndex;

/// https://piston-meta.mojang.com/v1/packages/<sha1>/<id>.json
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<PistonMetaArguments>,
    #[serde(
        rename = "minecraftArguments",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub minecraft_arguments: Option<String>,
    #[serde(
        rename = "inheritsFrom",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub inherits_from: Option<String>,
    #[serde(
        rename = "clientVersion",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub client_version: Option<String>,
    #[serde(rename = "assetIndex")]
    pub asset_index: PistonMetaAssetIndex,
    pub assets: String,
    #[serde(rename = "complianceLevel")]
    pub compliance_level: usize,
    pub downloads: PistonMetaDownloads,
    pub id: String,
    #[serde(rename = "javaVersion")]
    pub java_version: PistonMetaJavaVersion,
    pub libraries: Vec<PistonMetaLibraries>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logging: Option<PistonMetaLogging>,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "minimumLauncherVersion")]
    pub minimum_launcher_version: usize,
    #[serde(rename = "type")]
    pub release_type: String,
    pub time: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaArguments {
    #[serde(default)]
    pub game: Vec<PistonMetaGenericArgument>,
    #[serde(default)]
    pub jvm: Vec<PistonMetaGenericArgument>,
}

#[derive(Debug, Clone)]
pub enum PistonMetaGenericArgument {
    Plain(String),
    Rule(PistonMetaRuleArgument),
}

impl Serialize for PistonMetaGenericArgument {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Plain(value) => value.serialize(serializer),
            Self::Rule(rule) => rule.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for PistonMetaGenericArgument {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ArgumentVisitor;

        impl<'de> Visitor<'de> for ArgumentVisitor {
            type Value = PistonMetaGenericArgument;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string or rule argument object")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(PistonMetaGenericArgument::Plain(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(PistonMetaGenericArgument::Plain(value))
            }

            fn visit_map<A>(self, map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                PistonMetaRuleArgument::deserialize(MapAccessDeserializer::new(map))
                    .map(PistonMetaGenericArgument::Rule)
            }
        }

        deserializer.deserialize_any(ArgumentVisitor)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaRuleArgument {
    pub rules: Vec<PistonMetaRuleArgumentRules>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<ContinuousArgument>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaRuleArgumentRules {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<HashMap<String, bool>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<OperatingSystem>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OperatingSystem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ContinuousArgument {
    Single(String),
    Multi(Vec<String>),
}

impl Serialize for ContinuousArgument {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Single(value) => value.serialize(serializer),
            Self::Multi(values) => values.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ContinuousArgument {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ContinuousArgumentVisitor;

        impl<'de> Visitor<'de> for ContinuousArgumentVisitor {
            type Value = ContinuousArgument;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string or sequence of strings")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(ContinuousArgument::Single(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(ContinuousArgument::Single(value))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut values = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(item) = seq.next_element::<String>()? {
                    values.push(item);
                }
                Ok(ContinuousArgument::Multi(values))
            }
        }

        deserializer.deserialize_any(ContinuousArgumentVisitor)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaDownloads {
    pub client: PistonMetaDownload,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaDownload {
    pub sha1: String,
    pub size: usize,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaJavaVersion {
    pub component: String,
    #[serde(rename = "majorVersion")]
    pub major_version: usize,
}

#[derive(Debug, Clone)]
pub struct PistonMetaLibraries {
    pub name: String,
    pub source: PistonMetaLibrariesSource,
    pub natives: Option<HashMap<String, String>>,
    pub rules: Option<Vec<PistonMetaRuleArgumentRules>>,
    pub extract: Option<PistonMetaLibrariesExtract>,
}

#[derive(Debug, Clone)]
pub enum PistonMetaLibrariesSource {
    Downloads {
        downloads: PistonMetaLibrariesDownloads,
        extra: serde_json::Map<String, serde_json::Value>,
    },
    Maven {
        url: Option<String>,
        sha1: Option<String>,
        size: Option<usize>,
        extra: serde_json::Map<String, serde_json::Value>,
    },
}

fn serialize_library_source_entries<M: SerializeMap>(
    map: &mut M,
    source: &PistonMetaLibrariesSource,
) -> Result<(), M::Error> {
    match source {
        PistonMetaLibrariesSource::Downloads { downloads, extra } => {
            map.serialize_entry("downloads", downloads)?;
            for (key, value) in extra {
                map.serialize_entry(key, value)?;
            }
        }
        PistonMetaLibrariesSource::Maven {
            url,
            sha1,
            size,
            extra,
        } => {
            if let Some(url) = url {
                map.serialize_entry("url", url)?;
            }
            if let Some(sha1) = sha1 {
                map.serialize_entry("sha1", sha1)?;
            }
            if let Some(size) = size {
                map.serialize_entry("size", size)?;
            }
            for (key, value) in extra {
                map.serialize_entry(key, value)?;
            }
        }
    }
    Ok(())
}

fn finish_library_source(
    downloads: Option<PistonMetaLibrariesDownloads>,
    url: Option<String>,
    sha1: Option<String>,
    size: Option<usize>,
    mut extra: serde_json::Map<String, serde_json::Value>,
) -> PistonMetaLibrariesSource {
    if let Some(downloads) = downloads {
        if let Some(url) = url {
            extra.insert("url".to_owned(), serde_json::Value::String(url));
        }
        if let Some(sha1) = sha1 {
            extra.insert("sha1".to_owned(), serde_json::Value::String(sha1));
        }
        if let Some(size) = size {
            extra.insert("size".to_owned(), serde_json::Value::from(size));
        }
        PistonMetaLibrariesSource::Downloads { downloads, extra }
    } else {
        PistonMetaLibrariesSource::Maven {
            url,
            sha1,
            size,
            extra,
        }
    }
}

impl Serialize for PistonMetaLibrariesSource {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(None)?;
        serialize_library_source_entries(&mut map, self)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for PistonMetaLibrariesSource {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SourceVisitor;

        impl<'de> Visitor<'de> for SourceVisitor {
            type Value = PistonMetaLibrariesSource;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a library source object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut downloads: Option<PistonMetaLibrariesDownloads> = None;
                let mut url: Option<String> = None;
                let mut sha1: Option<String> = None;
                let mut size: Option<usize> = None;
                let mut extra = serde_json::Map::new();

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "downloads" => {
                            match map.next_value::<Option<PistonMetaLibrariesDownloads>>()? {
                                Some(value) => downloads = Some(value),
                                None => {
                                    extra.insert(key, serde_json::Value::Null);
                                }
                            }
                        }
                        "url" => url = map.next_value()?,
                        "sha1" => sha1 = map.next_value()?,
                        "size" => size = map.next_value()?,
                        _ => {
                            extra.insert(key, map.next_value()?);
                        }
                    }
                }

                Ok(finish_library_source(downloads, url, sha1, size, extra))
            }
        }

        deserializer.deserialize_map(SourceVisitor)
    }
}

impl Serialize for PistonMetaLibraries {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &self.name)?;
        serialize_library_source_entries(&mut map, &self.source)?;
        if let Some(natives) = &self.natives {
            map.serialize_entry("natives", natives)?;
        }
        if let Some(rules) = &self.rules {
            map.serialize_entry("rules", rules)?;
        }
        if let Some(extract) = &self.extract {
            map.serialize_entry("extract", extract)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for PistonMetaLibraries {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct LibraryVisitor;

        impl<'de> Visitor<'de> for LibraryVisitor {
            type Value = PistonMetaLibraries;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a library metadata object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut name: Option<String> = None;
                let mut natives: Option<HashMap<String, String>> = None;
                let mut rules: Option<Vec<PistonMetaRuleArgumentRules>> = None;
                let mut extract: Option<PistonMetaLibrariesExtract> = None;
                let mut downloads: Option<PistonMetaLibrariesDownloads> = None;
                let mut url: Option<String> = None;
                let mut sha1: Option<String> = None;
                let mut size: Option<usize> = None;
                let mut extra = serde_json::Map::new();

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "name" => name = Some(map.next_value()?),
                        "natives" => natives = map.next_value()?,
                        "rules" => rules = map.next_value()?,
                        "extract" => extract = map.next_value()?,
                        "downloads" => {
                            match map.next_value::<Option<PistonMetaLibrariesDownloads>>()? {
                                Some(value) => downloads = Some(value),
                                None => {
                                    extra.insert(key, serde_json::Value::Null);
                                }
                            }
                        }
                        "url" => url = map.next_value()?,
                        "sha1" => sha1 = map.next_value()?,
                        "size" => size = map.next_value()?,
                        _ => {
                            extra.insert(key, map.next_value()?);
                        }
                    }
                }

                let name = name.ok_or_else(|| de::Error::missing_field("name"))?;
                let source = finish_library_source(downloads, url, sha1, size, extra);

                Ok(PistonMetaLibraries {
                    name,
                    source,
                    natives,
                    rules,
                    extract,
                })
            }
        }

        deserializer.deserialize_map(LibraryVisitor)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaLibrariesExtract {
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaLibrariesDownloads {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<PistonMetaLibrariesDownloadsArtifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classifiers: Option<HashMap<String, PistonMetaLibrariesDownloadsArtifact>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaLibrariesDownloadsArtifact {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<usize>,
    pub url: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaLogging {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<PistonMetaLoggingSide>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaLoggingSide {
    pub argument: String,
    pub file: PistonMetaLoggingSideFile,
    #[serde(rename = "type")]
    pub logging_type: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PistonMetaLoggingSideFile {
    pub id: String,
    pub sha1: String,
    pub size: usize,
    pub url: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_arguments_and_libraries_without_buffering() {
        let plain: PistonMetaGenericArgument = serde_json::from_str(r#""--demo""#).unwrap();
        assert!(matches!(plain, PistonMetaGenericArgument::Plain(ref s) if s == "--demo"));
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#""--demo""#);

        let rule: PistonMetaGenericArgument = serde_json::from_str(
            r#"{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":["-Xmx2G","-XX:+UseG1GC"]}"#,
        )
        .unwrap();
        assert!(matches!(
            rule,
            PistonMetaGenericArgument::Rule(PistonMetaRuleArgument {
                value: Some(ContinuousArgument::Multi(ref items)),
                ..
            }) if items.len() == 2
        ));

        let single: ContinuousArgument = serde_json::from_str(r#""-Dfoo=bar""#).unwrap();
        assert!(matches!(single, ContinuousArgument::Single(ref s) if s == "-Dfoo=bar"));

        let downloads_lib: PistonMetaLibraries = serde_json::from_str(
            r#"{"name":"org.example:demo:1.0","downloads":{"artifact":{"path":"org/example/demo-1.0.jar","url":"https://example.invalid/demo.jar"}},"clientreq":true}"#,
        )
        .unwrap();
        match &downloads_lib.source {
            PistonMetaLibrariesSource::Downloads { downloads, extra } => {
                assert!(downloads.artifact.is_some());
                assert_eq!(extra.get("clientreq"), Some(&serde_json::Value::Bool(true)));
            }
            other => panic!("expected Downloads source, got {other:?}"),
        }
        let reencoded = serde_json::to_value(&downloads_lib).unwrap();
        assert_eq!(reencoded["name"], "org.example:demo:1.0");
        assert_eq!(reencoded["clientreq"], true);

        let maven_lib: PistonMetaLibraries = serde_json::from_str(
            r#"{"name":"net.fabricmc:loader:0.16.0","url":"https://maven.fabricmc.net/","sha1":"abc","size":42,"custom":"x"}"#,
        )
        .unwrap();
        match &maven_lib.source {
            PistonMetaLibrariesSource::Maven {
                url,
                sha1,
                size,
                extra,
            } => {
                assert_eq!(url.as_deref(), Some("https://maven.fabricmc.net/"));
                assert_eq!(sha1.as_deref(), Some("abc"));
                assert_eq!(*size, Some(42));
                assert_eq!(extra.get("custom"), Some(&serde_json::json!("x")));
            }
            other => panic!("expected Maven source, got {other:?}"),
        }
    }
}
