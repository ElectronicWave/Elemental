mod client;
mod endpoints;

use std::fmt;

use elemental_core::minecraft::MinecraftVersionId;
use elemental_schema::fabric::ProfileJson;
use elemental_schema::mojang::piston::PistonMetaData;
use serde::Deserialize;

use crate::{
    descriptors::DriverDescriptor,
    error::Result,
    families::version_json::{
        ProfileMergeBehavior, merge_profile_with_behavior, metadata_has_replaced_library_conflicts,
    },
    inspect::{InstalledDriver, LibraryPrefixSet},
    loader_version::LoaderVersionId,
};

pub use client::{MetaLoaderCatalog, MetaLoaderSource};
pub use endpoints::MetaLoaderEndpoints;

/// Static declaration for a Fabric/Quilt-style Meta API loader.
///
/// Mirrors [`crate::families::installer::MavenInstallerSpec`] so adding a new
/// Meta-API loader requires only static data instead of new generic driver or
/// catalog instantiations.
#[derive(Clone, Copy)]
pub struct MetaLoaderSpec {
    pub descriptor: DriverDescriptor,
    pub family_name: &'static str,
    pub api_version: &'static str,
    pub meta_origin: &'static str,
    pub maven_origin: &'static str,
    pub known_origins: &'static [&'static str],
    pub profile_id_prefix: &'static str,
    pub loader_libraries: LibraryPrefixSet,
    pub merge_behavior: &'static (dyn ProfileMergeBehavior + Sync),
    pub metadata_filter: Option<fn(&PistonMetaData) -> bool>,
}

impl fmt::Debug for MetaLoaderSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MetaLoaderSpec")
            .field("descriptor", &self.descriptor)
            .field("family_name", &self.family_name)
            .field("api_version", &self.api_version)
            .field("meta_origin", &self.meta_origin)
            .field("maven_origin", &self.maven_origin)
            .field("profile_id_prefix", &self.profile_id_prefix)
            .finish_non_exhaustive()
    }
}

impl MetaLoaderSpec {
    pub fn descriptor(&self) -> DriverDescriptor {
        self.descriptor
    }

    pub fn merge_profile(
        &self,
        base_metadata: PistonMetaData,
        profile: ProfileJson,
    ) -> Result<PistonMetaData> {
        merge_profile_with_behavior(self.merge_behavior, base_metadata, profile)
    }

    pub fn local_metadata_needs_refresh(
        &self,
        metadata: &PistonMetaData,
        game_version: &MinecraftVersionId,
        loader_version: &LoaderVersionId,
    ) -> bool {
        let expected_id = format!("{}{loader_version}-{game_version}", self.profile_id_prefix);
        metadata.id != expected_id
            || metadata.inherits_from.as_deref() != Some(game_version.as_str())
            || self
                .loader_libraries
                .version(metadata)
                .is_none_or(|installed| installed != loader_version.as_str())
            || metadata_has_replaced_library_conflicts(self.merge_behavior, metadata)
    }

    pub fn inspect_installed(&self, metadata: &PistonMetaData) -> Option<InstalledDriver> {
        if let Some(matches_metadata) = self.metadata_filter
            && !matches_metadata(metadata)
        {
            return None;
        }

        self.loader_libraries
            .installed_driver(metadata, self.descriptor)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MetaLoaderListEntry {
    pub loader: MetaLoaderVersion,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MetaLoaderVersion {
    pub version: String,
    #[serde(default)]
    pub stable: Option<bool>,
}
