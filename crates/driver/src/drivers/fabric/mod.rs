mod babric;
mod version;

use crate::{
    descriptors::{BABRIC_DRIVER, FABRIC_DRIVER, LEGACY_FABRIC_DRIVER},
    driver::ProfiledVersionJsonDriver,
    families::{
        meta_loader::{MetaLoaderCatalog, MetaLoaderEndpoints, MetaLoaderSource, MetaLoaderSpec},
        version_json::PASSTHROUGH_PROFILE_BEHAVIOR,
    },
    inspect::LibraryPrefixSet,
    url::Origin,
};

const FABRIC_META_ORIGIN: &str = "https://meta.fabricmc.net";
const FABRIC_MAVEN_ORIGIN: &str = "https://maven.fabricmc.net";
const LEGACY_FABRIC_META_ORIGIN: &str = "https://meta.legacyfabric.net";
const LEGACY_FABRIC_MAVEN_ORIGIN: &str = "https://maven.legacyfabric.net";
const BABRIC_META_ORIGIN: &str = "https://meta.babric.glass-launcher.net";
const BABRIC_MAVEN_ORIGIN: &str = "https://maven.glass-launcher.net/babric";

const KNOWN_FABRIC_ORIGINS: &[&str] = &[FABRIC_META_ORIGIN, FABRIC_MAVEN_ORIGIN];
const KNOWN_LEGACY_FABRIC_ORIGINS: &[&str] = &[
    LEGACY_FABRIC_META_ORIGIN,
    LEGACY_FABRIC_MAVEN_ORIGIN,
    FABRIC_MAVEN_ORIGIN,
];
const KNOWN_BABRIC_ORIGINS: &[&str] =
    &[BABRIC_META_ORIGIN, BABRIC_MAVEN_ORIGIN, FABRIC_MAVEN_ORIGIN];

const FABRIC_LOADER_LIBRARIES: LibraryPrefixSet =
    LibraryPrefixSet::new(&["net.fabricmc:fabric-loader:"]);
const LEGACY_FABRIC_LOADER_LIBRARIES: LibraryPrefixSet = LibraryPrefixSet::new(&[
    "net.fabricmc:fabric-loader:",
    "net.legacyfabric:fabric-loader:",
]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FabricFlavor {
    #[default]
    Fabric,
    LegacyFabric,
    Babric,
}

impl FabricFlavor {
    pub const fn spec(self) -> &'static MetaLoaderSpec {
        match self {
            Self::Fabric => &FABRIC_SPEC,
            Self::LegacyFabric => &LEGACY_FABRIC_SPEC,
            Self::Babric => &BABRIC_SPEC,
        }
    }

    pub fn endpoints(self) -> MetaLoaderEndpoints {
        MetaLoaderEndpoints::official(self.spec())
    }

    pub fn source(self) -> MetaLoaderSource {
        MetaLoaderSource::official(self.spec())
    }

    pub fn driver(self) -> ProfiledVersionJsonDriver {
        ProfiledVersionJsonDriver::for_meta_loader(self.spec())
    }

    pub fn catalog(self) -> MetaLoaderCatalog {
        MetaLoaderCatalog::for_spec(self.spec())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FabricOrigin {
    Meta,
    Maven,
}

impl Origin for FabricOrigin {
    fn canonical(self) -> &'static str {
        match self {
            Self::Meta => FABRIC_META_ORIGIN,
            Self::Maven => FABRIC_MAVEN_ORIGIN,
        }
    }

    fn all() -> &'static [Self] {
        const ALL: &[FabricOrigin] = &[FabricOrigin::Meta, FabricOrigin::Maven];
        ALL
    }
}

impl AsRef<str> for FabricOrigin {
    fn as_ref(&self) -> &str {
        self.canonical()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LegacyFabricOrigin {
    Meta,
    Maven,
}

impl Origin for LegacyFabricOrigin {
    fn canonical(self) -> &'static str {
        match self {
            Self::Meta => LEGACY_FABRIC_META_ORIGIN,
            Self::Maven => LEGACY_FABRIC_MAVEN_ORIGIN,
        }
    }

    fn all() -> &'static [Self] {
        const ALL: &[LegacyFabricOrigin] = &[LegacyFabricOrigin::Meta, LegacyFabricOrigin::Maven];
        ALL
    }
}

impl AsRef<str> for LegacyFabricOrigin {
    fn as_ref(&self) -> &str {
        self.canonical()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BabricOrigin {
    Meta,
    Maven,
}

impl Origin for BabricOrigin {
    fn canonical(self) -> &'static str {
        match self {
            Self::Meta => BABRIC_META_ORIGIN,
            Self::Maven => BABRIC_MAVEN_ORIGIN,
        }
    }

    fn all() -> &'static [Self] {
        const ALL: &[BabricOrigin] = &[BabricOrigin::Meta, BabricOrigin::Maven];
        ALL
    }
}

impl AsRef<str> for BabricOrigin {
    fn as_ref(&self) -> &str {
        self.canonical()
    }
}

pub const FABRIC_SPEC: MetaLoaderSpec = MetaLoaderSpec {
    descriptor: FABRIC_DRIVER,
    family_name: "fabric",
    api_version: "v2",
    meta_origin: FABRIC_META_ORIGIN,
    maven_origin: FABRIC_MAVEN_ORIGIN,
    known_origins: KNOWN_FABRIC_ORIGINS,
    profile_id_prefix: "fabric-loader-",
    loader_libraries: FABRIC_LOADER_LIBRARIES,
    merge_behavior: &PASSTHROUGH_PROFILE_BEHAVIOR,
    metadata_filter: Some(version::matches_modern_fabric),
};

pub const LEGACY_FABRIC_SPEC: MetaLoaderSpec = MetaLoaderSpec {
    descriptor: LEGACY_FABRIC_DRIVER,
    family_name: "legacyfabric",
    api_version: "v2",
    meta_origin: LEGACY_FABRIC_META_ORIGIN,
    maven_origin: LEGACY_FABRIC_MAVEN_ORIGIN,
    known_origins: KNOWN_LEGACY_FABRIC_ORIGINS,
    profile_id_prefix: "fabric-loader-",
    loader_libraries: LEGACY_FABRIC_LOADER_LIBRARIES,
    merge_behavior: &PASSTHROUGH_PROFILE_BEHAVIOR,
    metadata_filter: Some(version::matches_legacy_fabric),
};

pub const BABRIC_SPEC: MetaLoaderSpec = MetaLoaderSpec {
    descriptor: BABRIC_DRIVER,
    family_name: "babric",
    api_version: "v2",
    meta_origin: BABRIC_META_ORIGIN,
    maven_origin: BABRIC_MAVEN_ORIGIN,
    known_origins: KNOWN_BABRIC_ORIGINS,
    profile_id_prefix: "fabric-loader-",
    loader_libraries: FABRIC_LOADER_LIBRARIES,
    merge_behavior: &babric::BEHAVIOR,
    metadata_filter: Some(version::metadata_has_babric_markers),
};

pub fn endpoints() -> MetaLoaderEndpoints {
    MetaLoaderEndpoints::official(&FABRIC_SPEC)
}

pub fn source() -> MetaLoaderSource {
    MetaLoaderSource::official(&FABRIC_SPEC)
}

pub fn driver() -> ProfiledVersionJsonDriver {
    ProfiledVersionJsonDriver::for_meta_loader(&FABRIC_SPEC)
}

pub fn catalog() -> MetaLoaderCatalog {
    MetaLoaderCatalog::for_spec(&FABRIC_SPEC)
}

#[cfg(test)]
mod tests {
    use elemental_core::url::OriginPolicy;
    use elemental_schema::mojang::piston::PistonMetaData;

    use crate::families::meta_loader::MetaLoaderListEntry;

    use super::*;

    #[test]
    fn fabric_maven_mirror_rewrites_upstream_without_hijacking_other_flavors() {
        let policy = OriginPolicy::default()
            .with_override(
                FabricOrigin::Meta,
                "https://mirror.example/fabric-meta".to_owned(),
            )
            .expect("fabric meta mirror")
            .with_override(
                FabricOrigin::Maven,
                "https://mirror.example/fabric-maven".to_owned(),
            )
            .expect("fabric maven mirror");

        let fabric_endpoints = MetaLoaderEndpoints::new(&FABRIC_SPEC, policy.clone());
        assert_eq!(
            fabric_endpoints
                .game_versions_url()
                .expect("fabric game versions"),
            "https://mirror.example/fabric-meta/v2/versions/game"
        );
        assert_eq!(
            fabric_endpoints
                .rewrite_upstream("https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar")
                .expect("rewrite fabric maven"),
            "https://mirror.example/fabric-maven/net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar"
        );

        let legacy_endpoints = MetaLoaderEndpoints::new(&LEGACY_FABRIC_SPEC, policy);
        assert_eq!(
            legacy_endpoints
                .game_versions_url()
                .expect("legacy fabric game versions"),
            "https://meta.legacyfabric.net/v2/versions/game"
        );
    }

    #[test]
    fn babric_rewrite_keeps_sibling_paths_on_same_host() {
        let babric_endpoints = MetaLoaderEndpoints::official(&BABRIC_SPEC);
        let sibling = "https://maven.glass-launcher.net/releases/example/lib-1.0.jar";
        assert_eq!(
            babric_endpoints
                .rewrite_upstream(sibling)
                .expect("keep sibling path"),
            sibling
        );
    }

    #[test]
    fn meta_loader_list_entry_parses_fabric_and_quilt_shapes() {
        let fabric: MetaLoaderListEntry = serde_json::from_str(
            r#"{"loader":{"separator":".","build":1,"maven":"net.fabricmc:fabric-loader:0.16.0","version":"0.16.0","stable":true}}"#,
        )
        .expect("parse fabric loader entry");
        assert_eq!(fabric.loader.version, "0.16.0");
        assert_eq!(fabric.loader.stable, Some(true));

        let quilt: MetaLoaderListEntry = serde_json::from_str(
            r#"{"loader":{"maven":"org.quiltmc:quilt-loader:0.26.0","version":"0.26.0"}}"#,
        )
        .expect("parse quilt loader entry");
        assert_eq!(quilt.loader.version, "0.26.0");
        assert_eq!(quilt.loader.stable, None);
    }

    #[test]
    fn inspects_fabric_legacy_fabric_and_babric_distinctly() {
        let modern = metadata_with(
            "fabric-loader-0.16.0-1.20.1",
            "1.20.1",
            &["net.fabricmc:fabric-loader:0.16.0"],
        );
        assert_eq!(
            FABRIC_SPEC.inspect_installed(&modern).map(|d| d.driver),
            Some(FABRIC_DRIVER)
        );
        assert!(LEGACY_FABRIC_SPEC.inspect_installed(&modern).is_none());
        assert!(BABRIC_SPEC.inspect_installed(&modern).is_none());

        let legacy = metadata_with(
            "fabric-loader-0.16.0-1.12.2",
            "1.12.2",
            &["net.fabricmc:fabric-loader:0.16.0"],
        );
        assert_eq!(
            LEGACY_FABRIC_SPEC
                .inspect_installed(&legacy)
                .map(|d| d.driver),
            Some(LEGACY_FABRIC_DRIVER)
        );
        assert!(FABRIC_SPEC.inspect_installed(&legacy).is_none());

        let babric = metadata_with(
            "fabric-loader-0.16.0-b1.7.3",
            "b1.7.3",
            &[
                "net.fabricmc:fabric-loader:0.16.0",
                "babric:intermediary:b1.7.3",
            ],
        );
        assert_eq!(
            BABRIC_SPEC.inspect_installed(&babric).map(|d| d.driver),
            Some(BABRIC_DRIVER)
        );
        assert!(FABRIC_SPEC.inspect_installed(&babric).is_none());
        assert!(LEGACY_FABRIC_SPEC.inspect_installed(&babric).is_none());
    }

    fn metadata_with(id: &str, inherits_from: &str, libraries: &[&str]) -> PistonMetaData {
        let libraries = libraries
            .iter()
            .map(|name| serde_json::json!({ "name": name }))
            .collect::<Vec<_>>();
        serde_json::from_value(serde_json::json!({
            "assetIndex": {
                "id": "5",
                "sha1": "",
                "size": 0,
                "totalSize": 0,
                "url": "https://example.invalid/assets.json"
            },
            "assets": "5",
            "complianceLevel": 1,
            "downloads": {
                "client": {
                    "sha1": "",
                    "size": 0,
                    "url": "https://example.invalid/client.jar"
                }
            },
            "id": id,
            "inheritsFrom": inherits_from,
            "javaVersion": {
                "component": "java-runtime-gamma",
                "majorVersion": 17
            },
            "libraries": libraries,
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "minimumLauncherVersion": 21,
            "type": "release",
            "time": "2024-08-08T00:00:00Z",
            "releaseTime": "2024-08-08T00:00:00Z"
        }))
        .expect("version metadata")
    }
}
