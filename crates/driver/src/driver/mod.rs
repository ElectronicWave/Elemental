mod detect;
mod installer;
mod profiled;

use async_trait::async_trait;
use elemental_core::{
    minecraft::MinecraftVersionId,
    runtime::{RuntimeResolver, distribution::Distribution},
};
use elemental_infra::downloader::DownloadSession;
use elemental_schema::forge::ForgeInstallerProfile;

use crate::error::{Error, Result};
use crate::families::{
    installer::{
        InstallerArtifact, installer_has_client_processors, run_installer_client_processors,
        submit_installer_profile_libraries,
    },
    version_json::{
        InstanceStorage, PreparedVersionJsonInstance, ResolvedVersionJsonInstance,
        VersionJsonDownloadStatus, VersionJsonRemoteResolver,
    },
};
use crate::launch::RuntimeOptions;
use crate::loader_version::LoaderVersionId;

pub use crate::descriptors::DriverDescriptor;
pub use crate::inspect::InstalledDriver;
pub use detect::{
    InstalledInstance, InstanceDetectionFailure, InstanceProbe, ProbedInstance, inspect_instances,
};
pub use installer::{InstallerFamilyDriver, ResolvedInstallerFamilyVersion};
pub use profiled::{
    ProfiledVersionJsonDriver, ProfiledVersionJsonFamily, ProfiledVersionJsonFamilyExt,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrepareStage {
    ResolvingMetadata,
    Downloading,
    ExtractingNatives,
    RunningProcessor {
        family_name: String,
        index: usize,
        total: usize,
        jar: String,
    },
    Ready,
}

#[derive(Debug, Clone)]
pub struct InstallerExecutionPlan {
    pub family_name: &'static str,
    pub installer_artifact: InstallerArtifact,
    pub install_profile: ForgeInstallerProfile,
}

#[derive(Debug)]
pub struct ResolvedDriverPlan {
    pub instance: ResolvedVersionJsonInstance,
    pub remote_resolver: Box<dyn VersionJsonRemoteResolver>,
    pub download_status: Option<VersionJsonDownloadStatus>,
    pub installer: Option<InstallerExecutionPlan>,
}

pub struct PrepareRequest<'a> {
    pub session: &'a DownloadSession,
    pub instance: &'a InstanceStorage,
    pub game_version: &'a MinecraftVersionId,
    pub loader_version: Option<&'a LoaderVersionId>,
    pub runtime_options: &'a RuntimeOptions,
    pub runtime_resolver: &'a RuntimeResolver,
    pub on_stage: Option<&'a (dyn Fn(PrepareStage) + Send + Sync)>,
}

impl<'a> PrepareRequest<'a> {
    pub fn required_loader_version(&self, driver: DriverDescriptor) -> Result<&'a LoaderVersionId> {
        self.loader_version
            .ok_or_else(|| Error::LoaderVersionRequired {
                driver: driver.id.to_owned(),
            })
    }

    pub fn emit(&self, stage: PrepareStage) {
        if let Some(observer) = self.on_stage {
            observer(stage);
        }
    }
}

#[async_trait]
pub trait Driver: Send + Sync {
    fn descriptor(&self) -> DriverDescriptor;

    async fn inspect(&self, probe: &InstanceProbe) -> Result<Option<InstalledDriver>>;

    /// Resolves metadata and download sources needed to install or refresh an instance.
    async fn resolve(&self, request: &PrepareRequest<'_>) -> Result<ResolvedDriverPlan>;

    /// Verifies family-specific persisted state when loading an existing instance.
    async fn verify_prepared(
        &self,
        _instance: &InstanceStorage,
        _prepared: &PreparedVersionJsonInstance,
    ) -> Result<()> {
        Ok(())
    }

    /// Prepare a version for launch and return the common version JSON view.
    ///
    /// The result contains everything launch construction needs; family-specific
    /// installation state is not part of the public result.
    async fn prepare(&self, request: &PrepareRequest<'_>) -> Result<PreparedVersionJsonInstance> {
        request.emit(PrepareStage::ResolvingMetadata);
        let plan = self.resolve(request).await?;
        execute_prepare_plan(plan, request).await
    }

    /// Load a prepared version and return the common version JSON view.
    ///
    /// The result contains everything launch construction needs; family-specific
    /// installation state is not part of the public result.
    async fn load_prepared(
        &self,
        instance: &InstanceStorage,
    ) -> Result<PreparedVersionJsonInstance> {
        let prepared = load_and_finish_prepared(instance).await?;
        self.verify_prepared(instance, &prepared).await?;
        Ok(prepared)
    }
}

async fn execute_prepare_plan(
    plan: ResolvedDriverPlan,
    request: &PrepareRequest<'_>,
) -> Result<PreparedVersionJsonInstance> {
    let resolver = plan.remote_resolver.as_ref();

    let download_status = match plan.download_status {
        Some(status) if plan.installer.is_none() && status.is_downloaded() => status,
        _ => {
            request.emit(PrepareStage::Downloading);
            plan.instance
                .submit_install_batches(resolver, request.session)
                .await?;
            if let Some(installer) = &plan.installer {
                submit_installer_profile_libraries(
                    request.session,
                    request.instance,
                    &installer.install_profile,
                    installer.family_name,
                    &|raw_url, artifact_path| resolver.artifact_url(raw_url, artifact_path),
                )
                .await?;
            }
            request.session.success().await?;
            plan.instance.download_status()?
        }
    };

    request.emit(PrepareStage::ExtractingNatives);
    let prepared = plan
        .instance
        .finish_preparation_with_download_status(download_status)
        .await?;

    if let Some(installer) = &plan.installer
        && installer_has_client_processors(&installer.install_profile)
    {
        let runtime = resolve_installer_runtime(
            prepared.required_java_major_version(),
            installer.family_name,
            request.runtime_options,
            request.runtime_resolver,
        )
        .await?;
        let on_processor = |index: usize, total: usize, jar: &str| {
            request.emit(PrepareStage::RunningProcessor {
                family_name: installer.family_name.to_owned(),
                index,
                total,
                jar: jar.to_owned(),
            });
        };
        run_installer_client_processors(
            &runtime,
            request.instance,
            &installer.installer_artifact,
            &installer.install_profile,
            installer.family_name,
            request
                .on_stage
                .map(|_| &on_processor as &(dyn Fn(usize, usize, &str) + Send + Sync)),
        )
        .await?;
    }

    request.emit(PrepareStage::Ready);
    Ok(prepared)
}

async fn load_and_finish_prepared(
    instance: &InstanceStorage,
) -> Result<PreparedVersionJsonInstance> {
    ResolvedVersionJsonInstance::load(instance.clone())?
        .finish_preparation()
        .await
}

async fn resolve_installer_runtime(
    preferred_major_version: usize,
    family_name: &str,
    runtime_options: &RuntimeOptions,
    runtime_resolver: &RuntimeResolver,
) -> Result<Distribution> {
    if let Some(distribution) = runtime_options.runtime_override.as_ref() {
        if let Some(required_major_version) = runtime_options.runtime_major_version {
            distribution
                .require_compatible(required_major_version, runtime_options.runtime_validation)?;
        }
        return Ok(distribution.clone());
    }

    if let Some(required_major_version) = runtime_options.runtime_major_version {
        return Ok(runtime_resolver.resolve(required_major_version).await?);
    }

    let distributions = runtime_resolver.distributions().await;
    if let Some(runtime) = distributions
        .iter()
        .find(|runtime| runtime.matches_java_major_version(preferred_major_version))
    {
        return Ok(runtime.clone());
    }

    distributions
        .into_iter()
        .next()
        .ok_or_else(|| Error::InstallerRuntimeNotFound {
            family_name: family_name.to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, sync::Arc, time::SystemTime};

    use async_trait::async_trait;
    use elemental_core::runtime::provider::{RuntimeProvider, RuntimeProviderList};

    use super::*;

    struct TestRuntimeProvider {
        roots: Vec<PathBuf>,
    }

    #[async_trait]
    impl RuntimeProvider for TestRuntimeProvider {
        async fn list(&self) -> Vec<PathBuf> {
            self.roots.clone()
        }

        fn name(&self) -> &'static str {
            "TestRuntime"
        }
    }

    #[tokio::test]
    async fn installer_runtime_prefers_game_java_then_uses_an_available_runtime() {
        let root = test_root("preferred-runtime");
        let java_17 = create_runtime(&root, 17);
        let java_21 = create_runtime(&root, 21);
        let resolver = runtime_resolver(vec![java_17, java_21]);
        let options = RuntimeOptions::default();

        let preferred = resolve_installer_runtime(17, "test", &options, &resolver)
            .await
            .expect("resolve preferred runtime");
        assert_eq!(preferred.java_major_version(), Some(17));

        let fallback = resolve_installer_runtime(25, "test", &options, &resolver)
            .await
            .expect("resolve fallback runtime");
        assert_eq!(fallback.java_major_version(), Some(21));

        fs::remove_dir_all(root).expect("remove test runtimes");
    }

    #[tokio::test]
    async fn installer_runtime_accepts_an_explicit_override_for_another_game_version() {
        let root = test_root("explicit-runtime");
        let resolver = runtime_resolver(vec![create_runtime(&root, 21)]);
        let distribution = resolver.resolve(21).await.expect("resolve Java 21");
        let options = RuntimeOptions::default().set_runtime_override(distribution);

        let runtime = resolve_installer_runtime(25, "test", &options, &resolver)
            .await
            .expect("use explicit installer runtime");
        assert_eq!(runtime.java_major_version(), Some(21));

        fs::remove_dir_all(root).expect("remove test runtime");
    }

    fn runtime_resolver(roots: Vec<PathBuf>) -> RuntimeResolver {
        let providers: RuntimeProviderList = vec![Arc::new(TestRuntimeProvider { roots })];
        RuntimeResolver::new(providers)
    }

    fn create_runtime(root: &std::path::Path, major: usize) -> PathBuf {
        let path = root.join(format!("java-{major}"));
        fs::create_dir_all(&path).expect("create test runtime");
        fs::write(
            path.join("release"),
            format!("JAVA_VERSION=\"{major}.0.1\"\n"),
        )
        .expect("write test runtime release");
        path
    }

    fn test_root(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("system clock is before the Unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "elemental-driver-{name}-{}-{nonce}",
            std::process::id()
        ))
    }
}
