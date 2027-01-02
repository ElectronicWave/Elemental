use crate::{
    error::Result,
    url::{OriginEndpoints, OriginPolicy},
};

use super::MetaLoaderSpec;

#[derive(Debug, Clone)]
pub struct MetaLoaderEndpoints {
    spec: &'static MetaLoaderSpec,
    origin_policy: OriginPolicy,
}

impl MetaLoaderEndpoints {
    pub fn new(spec: &'static MetaLoaderSpec, origin_policy: OriginPolicy) -> Self {
        Self {
            spec,
            origin_policy,
        }
    }

    pub fn official(spec: &'static MetaLoaderSpec) -> Self {
        Self::new(spec, OriginPolicy::default())
    }

    pub fn with_overrides(
        spec: &'static MetaLoaderSpec,
        meta_origin: String,
        maven_origin: String,
    ) -> Result<Self> {
        let policy = OriginPolicy::default()
            .with_override(spec.meta_origin, meta_origin)?
            .with_override(spec.maven_origin, maven_origin)?;
        Ok(Self::new(spec, policy))
    }

    pub fn spec(&self) -> &'static MetaLoaderSpec {
        self.spec
    }

    pub fn origin_policy(&self) -> &OriginPolicy {
        &self.origin_policy
    }

    pub fn origin_endpoints(&self) -> OriginEndpoints {
        OriginEndpoints::new(self.spec.known_origins, self.origin_policy.clone())
    }

    pub fn game_versions_url(&self) -> Result<String> {
        self.resolve_meta_segments(&[self.spec.api_version, "versions", "game"])
    }

    pub fn loader_versions_url(&self, game_version: &str) -> Result<String> {
        self.resolve_meta_segments(&[self.spec.api_version, "versions", "loader", game_version])
    }

    pub fn loader_profile_url(&self, game_version: &str, loader_version: &str) -> Result<String> {
        self.resolve_meta_segments(&[
            self.spec.api_version,
            "versions",
            "loader",
            game_version,
            loader_version,
        ])
    }

    pub fn profile_json_url(&self, game_version: &str, loader_version: &str) -> Result<String> {
        self.resolve_meta_segments(&[
            self.spec.api_version,
            "versions",
            "loader",
            game_version,
            loader_version,
            "profile",
            "json",
        ])
    }

    pub fn rewrite_upstream(&self, raw_url: &str) -> Result<String> {
        Ok(self
            .origin_policy
            .try_rewrite_origin_url(self.spec.known_origins, raw_url)?
            .unwrap_or_else(|| raw_url.to_owned()))
    }

    fn resolve_meta_segments(&self, segments: &[&str]) -> Result<String> {
        Ok(self
            .origin_policy
            .resolve_segments(self.spec.meta_origin, segments)?)
    }
}
