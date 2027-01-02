use async_trait::async_trait;
use elemental_core::{
    http::{RequestBuilderExt, SwappableClient},
    minecraft::MinecraftVersionId,
};
use elemental_schema::fabric::{GameVersion as MetaGameVersion, ProfileJson};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use crate::{
    catalog::{GameVersion, GameVersionCatalog, LoaderRelease, LoaderVersionCatalog},
    error::Result,
    loader_version::LoaderVersionId,
    url::OriginPolicy,
};

use super::{MetaLoaderEndpoints, MetaLoaderListEntry, MetaLoaderSpec};

#[derive(Debug, Clone)]
pub struct MetaLoaderSource {
    client: SwappableClient,
    endpoints: MetaLoaderEndpoints,
}

impl MetaLoaderSource {
    pub fn new(endpoints: MetaLoaderEndpoints) -> Self {
        Self {
            client: SwappableClient::default(),
            endpoints,
        }
    }

    pub fn official(spec: &'static MetaLoaderSpec) -> Self {
        Self::new(MetaLoaderEndpoints::official(spec))
    }

    pub fn with_policy(spec: &'static MetaLoaderSpec, origin_policy: OriginPolicy) -> Self {
        Self::new(MetaLoaderEndpoints::new(spec, origin_policy))
    }

    pub fn with_client(endpoints: MetaLoaderEndpoints, client: reqwest::Client) -> Self {
        Self {
            client: SwappableClient::from_client(client),
            endpoints,
        }
    }

    pub fn with_http_client(mut self, client: SwappableClient) -> Self {
        self.client = client;
        self
    }

    pub fn with_headers(mut self, headers: HeaderMap) -> Self {
        self.client = self.client.with_headers(headers);
        self
    }

    pub fn with_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.client = self.client.with_header(name, value);
        self
    }

    pub fn spec(&self) -> &'static MetaLoaderSpec {
        self.endpoints.spec()
    }

    pub fn endpoints(&self) -> &MetaLoaderEndpoints {
        &self.endpoints
    }

    pub async fn game_versions(&self) -> Result<Vec<MetaGameVersion>> {
        let url = self.endpoints.game_versions_url()?;
        Ok(self.client.get(url.as_str()).send_json().await?)
    }

    pub async fn loader_versions(&self, game_version: &str) -> Result<Vec<MetaLoaderListEntry>> {
        let url = self.endpoints.loader_versions_url(game_version)?;
        Ok(self.client.get(url.as_str()).send_json().await?)
    }

    pub async fn profile_json(
        &self,
        game_version: &str,
        loader_version: &str,
    ) -> Result<ProfileJson> {
        let url = self
            .endpoints
            .profile_json_url(game_version, loader_version)?;
        Ok(self.client.get(url.as_str()).send_json().await?)
    }
}

#[derive(Debug, Clone)]
pub struct MetaLoaderCatalog {
    source: MetaLoaderSource,
}

impl MetaLoaderCatalog {
    pub fn new(source: MetaLoaderSource) -> Self {
        Self { source }
    }

    pub fn for_spec(spec: &'static MetaLoaderSpec) -> Self {
        Self::new(MetaLoaderSource::official(spec))
    }

    pub fn source(&self) -> &MetaLoaderSource {
        &self.source
    }
}

#[async_trait]
impl GameVersionCatalog for MetaLoaderCatalog {
    async fn game_versions(&self) -> Result<Vec<GameVersion>> {
        Ok(self
            .source
            .game_versions()
            .await?
            .into_iter()
            .map(|version| GameVersion {
                id: MinecraftVersionId::from(version.version),
                channel: Some(if version.stable { "stable" } else { "snapshot" }.to_owned()),
            })
            .collect())
    }
}

#[async_trait]
impl LoaderVersionCatalog for MetaLoaderCatalog {
    async fn loader_versions(
        &self,
        game_version: &MinecraftVersionId,
    ) -> Result<Vec<LoaderRelease>> {
        Ok(self
            .source
            .loader_versions(game_version.as_str())
            .await?
            .into_iter()
            .map(|entry| {
                let release = LoaderRelease::new(
                    game_version.clone(),
                    LoaderVersionId::from(entry.loader.version),
                );
                match entry.loader.stable {
                    Some(true) => release.with_channel(Some("stable".to_owned())),
                    Some(false) => release.with_channel(Some("unstable".to_owned())),
                    None => release,
                }
            })
            .collect())
    }
}
