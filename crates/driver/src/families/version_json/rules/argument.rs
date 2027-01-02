use elemental_schema::mojang::piston::{OperatingSystem, PistonMetaRuleArgumentRules};

use super::{OperatingSystemExt, PistonMetaRuleExt, VersionJsonPlatform, VersionJsonRuleContext};

impl OperatingSystemExt for OperatingSystem {
    fn matches_platform(&self, platform: &VersionJsonPlatform) -> bool {
        if let Some(name) = &self.name
            && !matches_os_name(name, platform.os())
        {
            return false;
        }

        if let Some(arch) = &self.arch
            && arch != platform.arch()
        {
            return false;
        }

        true
    }
}

impl PistonMetaRuleExt for PistonMetaRuleArgumentRules {
    fn is_allowed(&self, context: &VersionJsonRuleContext) -> bool {
        context.allows_rule(self)
    }
}

fn matches_os_name(rule_name: &str, platform_name: &str) -> bool {
    if platform_name == "macos" {
        return rule_name == "macos" || rule_name == "macosx" || rule_name == "osx";
    }

    rule_name == platform_name
}
