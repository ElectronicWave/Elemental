use elemental_core::minecraft::{MinecraftVersion, MinecraftVersionId};

use crate::{
    catalog::LoaderRelease,
    descriptors::NEOFORGE_DRIVER,
    driver::InstallerFamilyDriver,
    families::installer::{
        InstallerMavenCatalog, InstallerMavenSource, MavenEndpoints, MavenInstallerSpec,
        merge_libraries_prefer_embedded,
    },
    inspect::{LibraryPrefixSet, ProfileIdPattern, ProfiledDriverIdentity},
    loader_version::LoaderVersionId,
    url::Origin,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NeoForgeOrigin;

impl Origin for NeoForgeOrigin {
    fn canonical(self) -> &'static str {
        "https://maven.neoforged.net/releases"
    }

    fn all() -> &'static [Self] {
        &[Self]
    }
}

impl AsRef<str> for NeoForgeOrigin {
    fn as_ref(&self) -> &str {
        self.canonical()
    }
}

const NEOFORGE_MARKERS: LibraryPrefixSet = LibraryPrefixSet::new(&[
    "net.neoforged:neoforge:",
    "net.neoforged:forge:",
    "net.neoforged:fmlloader:",
    "net.neoforged.fancymodloader:",
]);
const NEOFORGE_VERSION_LIBRARIES: LibraryPrefixSet =
    LibraryPrefixSet::new(&["net.neoforged:neoforge:", "net.neoforged:forge:"]);
const NEOFORGE_IDENTITY: ProfiledDriverIdentity = ProfiledDriverIdentity::new(
    NEOFORGE_DRIVER,
    NEOFORGE_MARKERS,
    NEOFORGE_VERSION_LIBRARIES,
    ProfileIdPattern::loader_prefixed("neoforge-"),
);

pub const NEOFORGE_SPEC: MavenInstallerSpec = MavenInstallerSpec {
    identity: NEOFORGE_IDENTITY,
    family_name: "neoforge",
    source_name: "neoforge source",
    loader_version_prefix: "neoforge-",
    canonical_origin: "https://maven.neoforged.net/releases",
    group: "net.neoforged",
    artifact: "neoforge",
    fixed_game_version: None,
    format_version: neoforge_version,
    parse_release: neoforge_release,
    merge_libraries: merge_libraries_prefer_embedded,
};

pub fn endpoints() -> MavenEndpoints {
    MavenEndpoints::official(&NEOFORGE_SPEC)
}

pub fn source() -> InstallerMavenSource {
    InstallerMavenSource::official(&NEOFORGE_SPEC)
}

pub fn driver() -> InstallerFamilyDriver {
    InstallerFamilyDriver::for_spec(&NEOFORGE_SPEC)
}

pub fn catalog() -> InstallerMavenCatalog {
    InstallerMavenCatalog::for_spec(&NEOFORGE_SPEC)
}

fn neoforge_version(
    _game_version: &MinecraftVersionId,
    loader_version: &LoaderVersionId,
) -> String {
    loader_version.as_str().to_owned()
}

fn neoforge_release(
    _spec: &MavenInstallerSpec,
    version: String,
) -> Option<(MinecraftVersionId, LoaderRelease)> {
    let game_version = infer_neoforge_game_version(version.as_str())?;
    Some((
        game_version.clone(),
        LoaderRelease::new(game_version, LoaderVersionId::from(version)),
    ))
}

fn infer_neoforge_game_version(loader_version: &str) -> Option<MinecraftVersionId> {
    let core_version = loader_version.split('-').next().unwrap_or(loader_version);
    let parts = core_version.split('.').collect::<Vec<&str>>();
    let [major, minor, ..] = parts.as_slice() else {
        return None;
    };

    let major_number = major.parse::<u32>().ok()?;
    let minor_number = minor.parse::<u32>().ok()?;
    if major_number >= 26 {
        let patch_number = match parts.get(2) {
            Some(patch) => patch.parse::<u32>().ok()?,
            None => 0,
        };

        return Some(
            MinecraftVersion::year_release(major_number, minor_number, patch_number).into_id(),
        );
    }

    Some(MinecraftVersion::legacy_release(1, major_number, minor_number).into_id())
}

#[cfg(test)]
mod tests {
    use elemental_schema::mojang::piston::PistonMetaData;

    use super::*;

    #[test]
    fn ignores_fancymodloader_version_when_inspecting_neoforge_version() {
        let metadata: PistonMetaData = serde_json::from_value(serde_json::json!({
            "assetIndex": {
                "id": "36",
                "sha1": "",
                "size": 0,
                "totalSize": 0,
                "url": "https://example.invalid/assets.json"
            },
            "assets": "36",
            "complianceLevel": 1,
            "downloads": {
                "client": {
                    "sha1": "",
                    "size": 0,
                    "url": "https://example.invalid/client.jar"
                }
            },
            "id": "neoforge-26.4.0.34-beta",
            "inheritsFrom": "26.4",
            "javaVersion": {
                "component": "java-runtime-epsilon",
                "majorVersion": 25
            },
            "libraries": [
                {"name": "net.neoforged.fancymodloader:earlydisplay:13.0.0"},
                {"name": "net.neoforged.fancymodloader:loader:13.0.0"}
            ],
            "mainClass": "example.Main",
            "minimumLauncherVersion": 21,
            "type": "release",
            "time": "2026-12-15T15:55:11.660344342",
            "releaseTime": "2026-12-15T15:55:11.660344342"
        }))
        .expect("version metadata");

        assert_eq!(
            NEOFORGE_IDENTITY
                .inspect_driver_version(&metadata)
                .as_deref(),
            Some("26.4.0.34-beta")
        );
    }
}
