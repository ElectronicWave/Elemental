use std::fmt;

use elemental_core::{
    http::{HttpClientConfig, SwappableClient},
    runtime::{RuntimeResolver, provider::RuntimeProviderList, providers::default_providers},
};
use elemental_infra::downloader::ElementalDownloader;

use crate::error::Result;

/// Shared, cloneable infrastructure handles used across a launcher host.
///
/// All fields are cheaply cloneable (`Arc`-backed) handles so an application can
/// construct one `LauncherEnv` and share the same HTTP client (connection pool,
/// proxy, timeouts), downloader (global concurrency, rate limits, cache, events),
/// and Java runtime discovery cache across [`super::Launcher`],
/// [`crate::AccountStore`], and host-owned subsystems.
#[derive(Debug, Clone)]
pub struct LauncherEnv {
    pub http_client: SwappableClient,
    pub downloader: ElementalDownloader,
    pub runtime_resolver: RuntimeResolver,
}

impl Default for LauncherEnv {
    fn default() -> Self {
        Self::builder().build()
    }
}

impl LauncherEnv {
    pub fn builder() -> LauncherEnvBuilder {
        LauncherEnvBuilder::new()
    }
}

#[derive(Default)]
pub struct LauncherEnvBuilder {
    http_client: Option<SwappableClient>,
    downloader: Option<ElementalDownloader>,
    runtime_resolver: Option<RuntimeResolver>,
    runtime_providers: Option<RuntimeProviderList>,
}

impl fmt::Debug for LauncherEnvBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LauncherEnvBuilder")
            .field("http_client", &self.http_client)
            .field("downloader", &self.downloader)
            .field("has_runtime_resolver", &self.runtime_resolver.is_some())
            .field(
                "runtime_providers",
                &self.runtime_providers.as_ref().map(Vec::len),
            )
            .finish()
    }
}

impl LauncherEnvBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the shared [`SwappableClient`] distributed to drivers, catalogs, and the default downloader.
    pub fn http_client(mut self, http_client: SwappableClient) -> Self {
        self.http_client = Some(http_client);
        self
    }

    /// Builds a [`SwappableClient`] from `config` and attaches it to this environment.
    pub fn http_client_config(self, config: HttpClientConfig) -> Result<Self> {
        Ok(self.http_client(SwappableClient::new(config)?))
    }

    pub fn downloader(mut self, downloader: ElementalDownloader) -> Self {
        self.downloader = Some(downloader);
        self
    }

    pub fn runtime_resolver(mut self, runtime_resolver: RuntimeResolver) -> Self {
        self.runtime_resolver = Some(runtime_resolver);
        self
    }

    pub fn runtime_providers(mut self, runtime_providers: RuntimeProviderList) -> Self {
        self.runtime_providers = Some(runtime_providers);
        self
    }

    pub fn build(self) -> LauncherEnv {
        let http_client = self.http_client.unwrap_or_else(|| {
            SwappableClient::try_default().expect("default HTTP client configuration must be valid")
        });
        let downloader = self.downloader.unwrap_or_else(|| {
            ElementalDownloader::builder()
                .http_client(http_client.clone())
                .build()
                .expect("default downloader builder must be valid")
        });
        let runtime_resolver = self.runtime_resolver.unwrap_or_else(|| {
            RuntimeResolver::new(self.runtime_providers.unwrap_or_else(default_providers))
        });

        LauncherEnv {
            http_client,
            downloader,
            runtime_resolver,
        }
    }
}
