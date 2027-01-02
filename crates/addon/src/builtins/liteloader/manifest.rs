use std::{collections::HashMap, fmt};

use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};

mod release;

pub(super) use release::{collect_releases, select_build};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteLoaderRelease {
    pub game_version: String,
    pub loader_version: String,
    pub channel: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum LiteLoaderLibraryResolution {
    #[default]
    Release,
    Snapshot,
}

#[derive(Debug, Clone)]
pub(super) struct LiteLoaderSelectedBuild {
    pub(super) game_version: String,
    pub(super) repository: LiteLoaderManifestRepository,
    pub(super) common_libraries: Vec<LiteLoaderManifestLibrary>,
    pub(super) build: LiteLoaderManifestBuild,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct LiteLoaderManifest {
    pub(super) versions: HashMap<String, LiteLoaderManifestGameVersion>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct LiteLoaderManifestGameVersion {
    pub(super) repo: LiteLoaderManifestRepository,
    #[serde(default)]
    pub(super) artefacts: HashMap<String, HashMap<String, LiteLoaderManifestBuild>>,
    pub(super) snapshots: Option<LiteLoaderManifestSnapshots>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct LiteLoaderManifestRepository {
    pub(super) stream: LiteLoaderRepositoryStream,
    pub(super) url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) enum LiteLoaderRepositoryStream {
    #[serde(rename = "RELEASE")]
    Release,
    #[serde(rename = "SNAPSHOT")]
    Snapshot,
}

#[derive(Debug, Clone)]
pub(super) struct LiteLoaderManifestSnapshots {
    pub(super) libraries: Vec<LiteLoaderManifestLibrary>,
    pub(super) packages: HashMap<String, HashMap<String, LiteLoaderManifestBuild>>,
}

impl<'de> Deserialize<'de> for LiteLoaderManifestSnapshots {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SnapshotsVisitor;

        impl<'de> Visitor<'de> for SnapshotsVisitor {
            type Value = LiteLoaderManifestSnapshots;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a LiteLoader snapshots object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut libraries = Vec::new();
                let mut packages = HashMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if key == "libraries" {
                        libraries = map.next_value()?;
                    } else {
                        packages.insert(key, map.next_value()?);
                    }
                }
                Ok(LiteLoaderManifestSnapshots {
                    libraries,
                    packages,
                })
            }
        }

        deserializer.deserialize_map(SnapshotsVisitor)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct LiteLoaderManifestBuild {
    #[serde(rename = "tweakClass")]
    pub(super) tweak_class: String,
    #[serde(default)]
    pub(super) libraries: Vec<LiteLoaderManifestLibrary>,
    pub(super) stream: String,
    pub(super) file: String,
    pub(super) version: String,
    pub(super) timestamp: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct LiteLoaderManifestLibrary {
    pub(super) name: String,
    #[serde(default)]
    pub(super) url: String,
    #[serde(skip)]
    pub(super) resolution: LiteLoaderLibraryResolution,
}

impl LiteLoaderManifestLibrary {
    fn with_resolution(mut self, resolution: LiteLoaderLibraryResolution) -> Self {
        self.resolution = resolution;
        self
    }
}

impl LiteLoaderManifestBuild {
    fn with_library_resolution(mut self, resolution: LiteLoaderLibraryResolution) -> Self {
        for library in &mut self.libraries {
            library.resolution = resolution;
        }
        self
    }
}
