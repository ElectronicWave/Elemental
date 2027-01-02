use std::{fmt, path::PathBuf};

use elemental_core::{
    http::{HttpClientConfig, SwappableClient},
    runtime::{RuntimeResolver, provider::RuntimeProviderList},
};
use elemental_driver::families::version_json::{
    SharedInstanceLayout, SharedRootLayout, VersionJsonInstanceLayout, VersionJsonRootLayout,
};
use elemental_infra::downloader::ElementalDownloader;

use super::{Launcher, LauncherEnv, LauncherEnvBuilder};
use crate::{error::Result, origin::DriverOrigins, registration::DriverRegistration};

impl Launcher {
    pub fn builder() -> LauncherBuilder {
        LauncherBuilder::new()
    }
}

pub struct LauncherBuilder {
    storage_root: PathBuf,
    env: Option<LauncherEnv>,
    env_builder: LauncherEnvBuilder,
    root_layout: SharedRootLayout,
    instance_layout: SharedInstanceLayout,
    origins: DriverOrigins,
}

impl fmt::Debug for LauncherBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LauncherBuilder")
            .field("storage_root", &self.storage_root)
            .field("env", &self.env)
            .field("env_builder", &self.env_builder)
            .field("root_layout", &self.root_layout)
            .field("instance_layout", &self.instance_layout)
            .field("origins", &self.origins)
            .finish()
    }
}

impl Default for LauncherBuilder {
    fn default() -> Self {
        Self {
            storage_root: PathBuf::from(".minecraft"),
            env: None,
            env_builder: LauncherEnvBuilder::new(),
            root_layout: SharedRootLayout::default(),
            instance_layout: SharedInstanceLayout::default(),
            origins: DriverOrigins::default(),
        }
    }
}

impl LauncherBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn storage_root(mut self, storage_root: impl Into<PathBuf>) -> Self {
        self.storage_root = storage_root.into();
        self
    }

    /// Attaches a pre-built shared [`LauncherEnv`] to this launcher.
    pub fn env(mut self, env: LauncherEnv) -> Self {
        self.env = Some(env);
        self
    }

    /// Sets the shared [`SwappableClient`] distributed to built-in drivers,
    /// catalogs, and the default downloader.
    pub fn http_client(mut self, http_client: SwappableClient) -> Self {
        self.env_builder = self.env_builder.http_client(http_client);
        self
    }

    /// Builds a [`SwappableClient`] from `config` and attaches it to this builder.
    pub fn http_client_config(mut self, config: HttpClientConfig) -> Result<Self> {
        self.env_builder = self.env_builder.http_client_config(config)?;
        Ok(self)
    }

    pub fn downloader(mut self, downloader: ElementalDownloader) -> Self {
        self.env_builder = self.env_builder.downloader(downloader);
        self
    }

    pub fn runtime_resolver(mut self, runtime_resolver: RuntimeResolver) -> Self {
        self.env_builder = self.env_builder.runtime_resolver(runtime_resolver);
        self
    }

    pub fn runtime_providers(mut self, runtime_providers: RuntimeProviderList) -> Self {
        self.env_builder = self.env_builder.runtime_providers(runtime_providers);
        self
    }

    pub fn origin_overrides<F>(mut self, configure: F) -> Result<Self>
    where
        F: FnOnce(&mut DriverOrigins) -> Result<()>,
    {
        configure(&mut self.origins)?;
        Ok(self)
    }

    pub fn root_layout<L>(mut self, root_layout: L) -> Self
    where
        L: VersionJsonRootLayout + 'static,
    {
        self.root_layout = SharedRootLayout::new(root_layout);
        self
    }

    pub fn instance_layout<VL>(mut self, instance_layout: VL) -> Self
    where
        VL: VersionJsonInstanceLayout + 'static,
    {
        self.instance_layout = SharedInstanceLayout::new(instance_layout);
        self
    }

    pub fn build(self) -> Launcher {
        let env = self.env.unwrap_or_else(|| self.env_builder.build());
        Launcher::new(
            self.storage_root,
            env,
            self.root_layout,
            self.instance_layout,
            self.origins,
        )
    }

    /// Builds a launcher and registers third-party drivers.
    pub fn build_with_drivers(self, registrations: Vec<DriverRegistration>) -> Result<Launcher> {
        registrations
            .into_iter()
            .try_fold(self.build(), |launcher, registration| {
                launcher.register_driver(registration)
            })
    }
}
