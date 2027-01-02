use std::path::{Path, PathBuf};

use elemental_core::storage::layout::Layout;

use super::{BaseInstanceLayout, UnisolatedInstanceLayout};
use crate::families::version_json::{VersionJsonInstanceResource, platform::VersionJsonPlatform};

/// Fallback natives directory names checked after the platform-specific directory.
///
/// `natives` keeps Prism and older Elemental layouts working. PCL/XMCL use
/// `<instance>-natives`, which is derived from the instance name.
const NATIVES_DIR_CANDIDATES: &[&str] = &["natives"];

impl Layout<VersionJsonInstanceResource> for BaseInstanceLayout {
    fn get_resource(
        &self,
        root: &Path,
        _parent: Option<&Path>,
        resource: &VersionJsonInstanceResource,
    ) -> Option<PathBuf> {
        match resource {
            VersionJsonInstanceResource::Metadata => {
                let name = root.file_name()?.to_string_lossy().to_string();
                Some(root.join(format!("{name}.json")))
            }
            VersionJsonInstanceResource::Jar => {
                let name = root.file_name()?.to_string_lossy().to_string();
                Some(root.join(format!("{name}.jar")))
            }
            VersionJsonInstanceResource::Natives => {
                let name = root.file_name()?.to_string_lossy().to_string();
                let platform = VersionJsonPlatform::current().natives_dir_name();
                let instance_scoped = format!("{name}-natives");
                let existing = std::iter::once(platform.as_str())
                    .chain(NATIVES_DIR_CANDIDATES.iter().copied())
                    .chain(std::iter::once(instance_scoped.as_str()))
                    .map(|candidate| root.join(candidate))
                    .find(|candidate| candidate.is_dir());
                if let Some(existing) = existing {
                    return Some(existing);
                }
                Some(root.join(platform))
            }
            VersionJsonInstanceResource::GameDir => Some(root.to_path_buf()),
            VersionJsonInstanceResource::Elemental(Some(path)) => {
                Some(root.join(".elemental").join(path.as_path()))
            }
            VersionJsonInstanceResource::Elemental(None) => Some(root.join(".elemental")),
        }
    }

    fn name(&self) -> &'static str {
        "BaseInstance"
    }
}

impl Layout<VersionJsonInstanceResource> for UnisolatedInstanceLayout {
    fn get_resource(
        &self,
        root: &Path,
        parent: Option<&Path>,
        resource: &VersionJsonInstanceResource,
    ) -> Option<PathBuf> {
        match resource {
            VersionJsonInstanceResource::GameDir => parent.map(Path::to_path_buf),
            other => BaseInstanceLayout.get_resource(root, parent, other),
        }
    }

    fn name(&self) -> &'static str {
        "UnisolatedInstance"
    }
}
