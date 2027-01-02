use std::path::{Path, PathBuf};

use elemental_core::storage::layout::Layout;

use super::BaseRootLayout;
use crate::families::version_json::VersionJsonRootResource;

impl Layout<VersionJsonRootResource> for BaseRootLayout {
    fn get_resource(
        &self,
        root: &Path,
        _parent: Option<&Path>,
        resource: &VersionJsonRootResource,
    ) -> Option<PathBuf> {
        match resource {
            VersionJsonRootResource::Assets => Some(root.join("assets")),
            VersionJsonRootResource::AssetIndexes(Some(id)) => {
                let mut path = root.join("assets");
                path.push("indexes");
                path.push(format!("{}.json", id.as_str()));
                Some(path)
            }
            VersionJsonRootResource::AssetIndexes(None) => {
                let mut path = root.join("assets");
                path.push("indexes");
                Some(path)
            }
            VersionJsonRootResource::AssetObjects(Some(hash)) => {
                let prefix = hash.as_str().get(0..2)?;
                let mut path = root.join("assets");
                path.push("objects");
                path.push(prefix);
                path.push(hash.as_path());
                Some(path)
            }
            VersionJsonRootResource::AssetObjects(None) => {
                let mut path = root.join("assets");
                path.push("objects");
                Some(path)
            }
            VersionJsonRootResource::AssetLogConfigs(Some(id)) => {
                let mut path = root.join("assets");
                path.push("log_configs");
                path.push(id.as_path());
                Some(path)
            }
            VersionJsonRootResource::AssetLogConfigs(None) => {
                let mut path = root.join("assets");
                path.push("log_configs");
                Some(path)
            }
            VersionJsonRootResource::Versions(Some(name)) => {
                let mut path = root.join("versions");
                path.push(name.as_path());
                Some(path)
            }
            VersionJsonRootResource::Versions(None) => Some(root.join("versions")),
            VersionJsonRootResource::Libraries(Some(relative)) => {
                let mut path = root.join("libraries");
                path.push(relative.as_path());
                Some(path)
            }
            VersionJsonRootResource::Libraries(None) => Some(root.join("libraries")),
            VersionJsonRootResource::Elemental(Some(relative)) => {
                let mut path = root.join(".elemental");
                path.push(relative.as_path());
                Some(path)
            }
            VersionJsonRootResource::Elemental(None) => Some(root.join(".elemental")),
        }
    }

    fn name(&self) -> &'static str {
        "BaseRoot"
    }
}
