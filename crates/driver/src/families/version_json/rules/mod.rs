use std::{borrow::Cow, collections::HashMap};

use elemental_schema::mojang::piston::{
    OperatingSystem, PistonMetaLibraries, PistonMetaLibrariesDownloads,
    PistonMetaLibrariesDownloadsArtifact, PistonMetaRuleArgumentRules,
};

use crate::error::Result;

use super::VersionJsonPlatform;

mod argument;

#[derive(Debug, Clone)]
pub struct VersionJsonRuleContext {
    platform: VersionJsonPlatform,
    features: HashMap<String, bool>,
}

impl VersionJsonRuleContext {
    pub fn new(platform: VersionJsonPlatform, features: HashMap<String, bool>) -> Self {
        Self { platform, features }
    }

    pub fn current() -> Self {
        Self::new(VersionJsonPlatform::current(), HashMap::new())
    }

    pub fn matches_os(&self, os: &OperatingSystem) -> bool {
        os.matches_platform(&self.platform)
    }

    pub fn feature_enabled(&self, key: &str) -> bool {
        self.features.get(key).copied().unwrap_or(false)
    }

    /// Returns `true` when `rule` allows the action under this context.
    pub fn allows_rule(&self, rule: &PistonMetaRuleArgumentRules) -> bool {
        let mut action = rule.action == "allow";

        if let Some(os) = &rule.os
            && !self.matches_os(os)
        {
            action = !action;
        }

        if let Some(features) = &rule.features
            && !features
                .iter()
                .all(|(key, expected)| self.feature_enabled(key) == *expected)
        {
            action = !action;
        }

        action
    }

    /// Returns `true` when all `rules` are satisfied under this context.
    pub fn allows_rules(&self, rules: &[PistonMetaRuleArgumentRules]) -> bool {
        rules.iter().all(|rule| self.allows_rule(rule))
    }

    /// Returns `true` when `library`'s rules allow it under this context.
    pub fn allows_library(&self, library: &PistonMetaLibraries) -> bool {
        library
            .rules
            .as_deref()
            .map(|rules| self.allows_rules(rules))
            .unwrap_or(true)
    }

    /// Resolves download descriptors for `library` when allowed under this context.
    pub fn allowed_library_downloads<'a>(
        &self,
        library: &'a PistonMetaLibraries,
    ) -> Result<Option<Cow<'a, PistonMetaLibrariesDownloads>>> {
        if !self.allows_library(library) {
            return Ok(None);
        }
        self.platform.library_downloads(library).map(Some)
    }

    /// Resolves version artifacts for `library` when its rules allow the current context.
    pub fn allowed_version_artifacts(
        &self,
        library: &PistonMetaLibraries,
    ) -> Result<Vec<PistonMetaLibrariesDownloadsArtifact>> {
        if !self.allows_library(library) {
            return Ok(Vec::new());
        }
        self.platform.library_version_artifacts(library)
    }

    /// Resolves native archive artifacts for `library` when its rules allow the current context.
    pub fn allowed_native_source_artifacts(
        &self,
        library: &PistonMetaLibraries,
    ) -> Result<Vec<PistonMetaLibrariesDownloadsArtifact>> {
        if !self.allows_library(library) {
            return Ok(Vec::new());
        }
        self.platform.library_native_source_artifacts(library)
    }
}

pub trait OperatingSystemExt {
    fn matches_platform(&self, platform: &VersionJsonPlatform) -> bool;
}

pub trait PistonMetaRuleExt {
    fn is_allowed(&self, context: &VersionJsonRuleContext) -> bool;
}

pub trait PistonMetaRulesExt {
    fn are_allowed(&self, context: &VersionJsonRuleContext) -> bool;
}

impl PistonMetaRulesExt for [PistonMetaRuleArgumentRules] {
    fn are_allowed(&self, context: &VersionJsonRuleContext) -> bool {
        context.allows_rules(self)
    }
}
