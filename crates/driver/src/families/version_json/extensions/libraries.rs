use std::borrow::Cow;

use elemental_schema::mojang::piston::{
    PistonMetaLibraries, PistonMetaLibrariesDownloads, PistonMetaLibrariesDownloadsArtifact,
};

use crate::error::Result;

use super::super::{VersionJsonPlatform, VersionJsonRuleContext};

pub trait PistonMetaLibrariesExt {
    fn is_allowed(&self, context: &VersionJsonRuleContext) -> bool;
    fn downloads(&self) -> Result<Cow<'_, PistonMetaLibrariesDownloads>> {
        self.downloads_for(&VersionJsonPlatform::current())
    }
    fn downloads_for(
        &self,
        platform: &VersionJsonPlatform,
    ) -> Result<Cow<'_, PistonMetaLibrariesDownloads>>;
    fn version_artifacts(
        &self,
        platform: &VersionJsonPlatform,
    ) -> Result<Vec<PistonMetaLibrariesDownloadsArtifact>>;
    fn native_source_artifacts(
        &self,
        platform: &VersionJsonPlatform,
    ) -> Result<Vec<PistonMetaLibrariesDownloadsArtifact>>;
}

impl PistonMetaLibrariesExt for PistonMetaLibraries {
    fn is_allowed(&self, context: &VersionJsonRuleContext) -> bool {
        context.allows_library(self)
    }

    fn downloads_for(
        &self,
        platform: &VersionJsonPlatform,
    ) -> Result<Cow<'_, PistonMetaLibrariesDownloads>> {
        platform.library_downloads(self)
    }

    fn version_artifacts(
        &self,
        platform: &VersionJsonPlatform,
    ) -> Result<Vec<PistonMetaLibrariesDownloadsArtifact>> {
        platform.library_version_artifacts(self)
    }

    fn native_source_artifacts(
        &self,
        platform: &VersionJsonPlatform,
    ) -> Result<Vec<PistonMetaLibrariesDownloadsArtifact>> {
        platform.library_native_source_artifacts(self)
    }
}
