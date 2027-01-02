use std::{fmt::Debug, sync::Arc};

use async_trait::async_trait;
use elemental_core::minecraft::MinecraftVersionId;
use elemental_schema::{fabric::ProfileJson, mojang::piston::PistonMetaData};

use crate::{
    descriptors::DriverDescriptor,
    error::Result,
    families::{
        meta_loader::{MetaLoaderSource, MetaLoaderSpec},
        version_json::{
            InstanceStorage, PASSTHROUGH_PROFILE_BEHAVIOR, ResolvedVersionJsonInstance,
            ResolvedVersionJsonMetadata, VanillaFallbackRemoteResolver, VanillaSource,
            VersionJsonDownloadStatus, VersionJsonRemoteResolver, merge_profile_with_behavior,
            resolve_vanilla_metadata,
        },
    },
    inspect::{InstalledDriver, ProfiledDriverIdentity},
    loader_version::LoaderVersionId,
};

use super::{Driver, InstanceProbe, PrepareRequest, ResolvedDriverPlan};

#[async_trait]
pub trait ProfiledVersionJsonFamily: Debug + Send + Sync + 'static {
    fn descriptor(&self) -> DriverDescriptor;

    fn identity(&self) -> Option<ProfiledDriverIdentity> {
        None
    }

    fn remote_resolver(&self, vanilla_source: &VanillaSource)
    -> Box<dyn VersionJsonRemoteResolver>;

    async fn profile(
        &self,
        game_version: &MinecraftVersionId,
        loader_version: &LoaderVersionId,
    ) -> Result<ProfileJson>;

    fn merge_profile(
        &self,
        base_metadata: PistonMetaData,
        profile: ProfileJson,
    ) -> Result<PistonMetaData> {
        merge_profile_with_behavior(&PASSTHROUGH_PROFILE_BEHAVIOR, base_metadata, profile)
    }

    fn local_metadata_needs_refresh(
        &self,
        metadata: &PistonMetaData,
        game_version: &MinecraftVersionId,
        loader_version: &LoaderVersionId,
    ) -> bool {
        self.identity().is_some_and(|identity| {
            identity.local_metadata_needs_refresh(metadata, game_version, loader_version.as_str())
        })
    }

    fn inspect_installed(&self, metadata: &PistonMetaData) -> Option<InstalledDriver> {
        self.identity()
            .and_then(|identity| identity.inspect_installed(metadata))
    }
}

#[async_trait]
impl ProfiledVersionJsonFamily for MetaLoaderSource {
    fn descriptor(&self) -> DriverDescriptor {
        self.spec().descriptor
    }

    fn remote_resolver(
        &self,
        vanilla_source: &VanillaSource,
    ) -> Box<dyn VersionJsonRemoteResolver> {
        Box::new(VanillaFallbackRemoteResolver::for_origin_prefixes(
            self.spec().family_name,
            vanilla_source.endpoints().clone(),
            self.endpoints().origin_endpoints(),
        ))
    }

    async fn profile(
        &self,
        game_version: &MinecraftVersionId,
        loader_version: &LoaderVersionId,
    ) -> Result<ProfileJson> {
        self.profile_json(game_version.as_str(), loader_version.as_str())
            .await
    }

    fn merge_profile(
        &self,
        base_metadata: PistonMetaData,
        profile: ProfileJson,
    ) -> Result<PistonMetaData> {
        self.spec().merge_profile(base_metadata, profile)
    }

    fn local_metadata_needs_refresh(
        &self,
        metadata: &PistonMetaData,
        game_version: &MinecraftVersionId,
        loader_version: &LoaderVersionId,
    ) -> bool {
        self.spec()
            .local_metadata_needs_refresh(metadata, game_version, loader_version)
    }

    fn inspect_installed(&self, metadata: &PistonMetaData) -> Option<InstalledDriver> {
        self.spec().inspect_installed(metadata)
    }
}

#[derive(Debug, Clone)]
pub struct ProfiledVersionJsonDriver {
    family: Arc<dyn ProfiledVersionJsonFamily>,
    vanilla_source: VanillaSource,
}

impl ProfiledVersionJsonDriver {
    pub fn new(family: impl ProfiledVersionJsonFamily) -> Self {
        Self {
            family: Arc::new(family),
            vanilla_source: VanillaSource::default(),
        }
    }

    pub fn for_meta_loader(spec: &'static MetaLoaderSpec) -> Self {
        Self::new(MetaLoaderSource::official(spec))
    }

    pub fn with_vanilla_source(mut self, vanilla_source: VanillaSource) -> Self {
        self.vanilla_source = vanilla_source;
        self
    }

    pub fn descriptor(&self) -> DriverDescriptor {
        self.family.descriptor()
    }

    async fn resolve_or_load(
        &self,
        instance: &InstanceStorage,
        game_version: &MinecraftVersionId,
        loader_version: &LoaderVersionId,
    ) -> Result<(
        ResolvedVersionJsonInstance,
        Option<VersionJsonDownloadStatus>,
    )> {
        if let Some((resolved, status)) = try_load_downloaded_instance(instance)?
            && !self.family.local_metadata_needs_refresh(
                &resolved.metadata,
                game_version,
                loader_version,
            )
        {
            return Ok((resolved, Some(status)));
        }

        let base_metadata =
            resolve_vanilla_metadata(&self.vanilla_source, game_version.as_str()).await?;
        let profile = self.family.profile(game_version, loader_version).await?;
        let metadata = self.family.merge_profile(base_metadata.metadata, profile)?;
        let resolved =
            ResolvedVersionJsonMetadata::new(metadata, base_metadata.asset_index_objects)
                .persist(instance)
                .await?;
        Ok((resolved, None))
    }
}

#[async_trait]
impl Driver for ProfiledVersionJsonDriver {
    fn descriptor(&self) -> DriverDescriptor {
        ProfiledVersionJsonDriver::descriptor(self)
    }

    async fn inspect(&self, probe: &InstanceProbe) -> Result<Option<InstalledDriver>> {
        let Some(metadata) = &probe.metadata else {
            return Ok(None);
        };

        Ok(self.family.inspect_installed(metadata))
    }

    async fn resolve(&self, request: &PrepareRequest<'_>) -> Result<ResolvedDriverPlan> {
        let loader_version = request.required_loader_version(self.descriptor())?;
        let (instance, download_status) = self
            .resolve_or_load(request.instance, request.game_version, loader_version)
            .await?;
        Ok(ResolvedDriverPlan {
            instance,
            remote_resolver: self.family.remote_resolver(&self.vanilla_source),
            download_status,
            installer: None,
        })
    }
}

fn try_load_downloaded_instance(
    instance: &InstanceStorage,
) -> Result<Option<(ResolvedVersionJsonInstance, VersionJsonDownloadStatus)>> {
    match ResolvedVersionJsonInstance::load(instance.clone()) {
        Ok(resolved) => {
            let status = resolved.download_status()?;
            if status.is_downloaded() {
                return Ok(Some((resolved, status)));
            }
            Ok(None)
        }
        Err(error) if !error.is_not_found() => Err(error),
        Err(_) => Ok(None),
    }
}
