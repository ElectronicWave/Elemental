use crate::{
    descriptors::QUILT_DRIVER,
    driver::ProfiledVersionJsonDriver,
    families::{
        meta_loader::{MetaLoaderCatalog, MetaLoaderEndpoints, MetaLoaderSource, MetaLoaderSpec},
        version_json::PASSTHROUGH_PROFILE_BEHAVIOR,
    },
    inspect::LibraryPrefixSet,
    url::Origin,
};

const QUILT_META_ORIGIN: &str = "https://meta.quiltmc.org";
const QUILT_MAVEN_ORIGIN: &str = "https://maven.quiltmc.org/repository/release";

const KNOWN_QUILT_ORIGINS: &[&str] = &[QUILT_META_ORIGIN, QUILT_MAVEN_ORIGIN];
const QUILT_LOADER_LIBRARIES: LibraryPrefixSet =
    LibraryPrefixSet::new(&["org.quiltmc:quilt-loader:"]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuiltOrigin {
    Meta,
    Maven,
}

impl Origin for QuiltOrigin {
    fn canonical(self) -> &'static str {
        match self {
            Self::Meta => QUILT_META_ORIGIN,
            Self::Maven => QUILT_MAVEN_ORIGIN,
        }
    }

    fn all() -> &'static [Self] {
        const ALL: &[QuiltOrigin] = &[QuiltOrigin::Meta, QuiltOrigin::Maven];
        ALL
    }
}

impl AsRef<str> for QuiltOrigin {
    fn as_ref(&self) -> &str {
        self.canonical()
    }
}

pub const QUILT_SPEC: MetaLoaderSpec = MetaLoaderSpec {
    descriptor: QUILT_DRIVER,
    family_name: "quilt",
    api_version: "v3",
    meta_origin: QUILT_META_ORIGIN,
    maven_origin: QUILT_MAVEN_ORIGIN,
    known_origins: KNOWN_QUILT_ORIGINS,
    profile_id_prefix: "quilt-loader-",
    loader_libraries: QUILT_LOADER_LIBRARIES,
    merge_behavior: &PASSTHROUGH_PROFILE_BEHAVIOR,
    metadata_filter: None,
};

pub fn endpoints() -> MetaLoaderEndpoints {
    MetaLoaderEndpoints::official(&QUILT_SPEC)
}

pub fn source() -> MetaLoaderSource {
    MetaLoaderSource::official(&QUILT_SPEC)
}

pub fn driver() -> ProfiledVersionJsonDriver {
    ProfiledVersionJsonDriver::for_meta_loader(&QUILT_SPEC)
}

pub fn catalog() -> MetaLoaderCatalog {
    MetaLoaderCatalog::for_spec(&QUILT_SPEC)
}
