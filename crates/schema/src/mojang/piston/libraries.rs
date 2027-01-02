use std::{collections::HashMap, fmt};

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, MapAccess, Visitor},
    ser::SerializeMap,
};

use super::arguments::PistonMetaRuleArgumentRules;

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

#[derive(Default)]
struct LibrarySourceBuilder {
    downloads: Option<PistonMetaLibrariesDownloads>,
    url: Option<String>,
    sha1: Option<String>,
    size: Option<usize>,
    extra: serde_json::Map<String, serde_json::Value>,
}

impl LibrarySourceBuilder {
    fn accept_field<'de, A>(&mut self, key: String, map: &mut A) -> Result<(), A::Error>
    where
        A: MapAccess<'de>,
    {
        match key.as_str() {
            "downloads" => match map.next_value::<Option<PistonMetaLibrariesDownloads>>()? {
                Some(value) => self.downloads = Some(value),
                None => {
                    self.extra.insert(key, serde_json::Value::Null);
                }
            },
            "url" => self.url = map.next_value()?,
            "sha1" => self.sha1 = map.next_value()?,
            "size" => self.size = map.next_value()?,
            _ => {
                self.extra.insert(key, map.next_value()?);
            }
        }
        Ok(())
    }

    fn finish(mut self) -> PistonMetaLibrariesSource {
        if let Some(downloads) = self.downloads {
            if let Some(url) = self.url {
                self.extra
                    .insert("url".to_owned(), serde_json::Value::String(url));
            }
            if let Some(sha1) = self.sha1 {
                self.extra
                    .insert("sha1".to_owned(), serde_json::Value::String(sha1));
            }
            if let Some(size) = self.size {
                self.extra
                    .insert("size".to_owned(), serde_json::Value::from(size));
            }
            PistonMetaLibrariesSource::Downloads {
                downloads,
                extra: self.extra,
            }
        } else {
            PistonMetaLibrariesSource::Maven {
                url: self.url,
                sha1: self.sha1,
                size: self.size,
                extra: self.extra,
            }
        }
    }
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
                let mut source = LibrarySourceBuilder::default();
                while let Some(key) = map.next_key::<String>()? {
                    source.accept_field(key, &mut map)?;
                }
                Ok(source.finish())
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
                let mut source = LibrarySourceBuilder::default();

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "name" => name = Some(map.next_value()?),
                        "natives" => natives = map.next_value()?,
                        "rules" => rules = map.next_value()?,
                        "extract" => extract = map.next_value()?,
                        _ => source.accept_field(key, &mut map)?,
                    }
                }

                let name = name.ok_or_else(|| de::Error::missing_field("name"))?;
                Ok(PistonMetaLibraries {
                    name,
                    source: source.finish(),
                    natives,
                    rules,
                    extract,
                })
            }
        }

        deserializer.deserialize_map(LibraryVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_libraries_without_buffering() {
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
