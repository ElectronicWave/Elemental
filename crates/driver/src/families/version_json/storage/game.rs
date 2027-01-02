mod helpers;
mod storage_impl;

use std::path::{Path, PathBuf};

use elemental_core::storage::Storage;

use crate::{
    error::Result,
    families::version_json::layout::{VersionJsonInstanceLayout, VersionJsonRootLayout},
};

#[async_trait::async_trait]
pub trait VersionJsonGameStorageExt {
    type Layout: VersionJsonRootLayout;

    async fn ensure_instance<VL>(
        &self,
        name: String,
        version_layout: VL,
    ) -> Result<Storage<VL, Storage<Self::Layout>>>
    where
        Self::Layout: Clone,
        VL: VersionJsonInstanceLayout + Send;

    fn instance_exists<VL>(&self, name: impl AsRef<str>, version_layout: &VL) -> Result<bool>
    where
        VL: VersionJsonInstanceLayout;

    fn instance<VL>(
        &self,
        name: impl Into<String>,
        version_layout: VL,
    ) -> Result<Storage<VL, Storage<Self::Layout>>>
    where
        Self::Layout: Clone,
        VL: VersionJsonInstanceLayout;

    fn instance_names<VL>(&self, version_layout: &VL) -> Result<Vec<String>>
    where
        VL: VersionJsonInstanceLayout;

    fn instance_root(&self, name: impl AsRef<str>) -> Result<PathBuf>;

    fn instances<VL>(&self, version_layout: VL) -> Result<Vec<Storage<VL, Storage<Self::Layout>>>>
    where
        Self::Layout: Clone,
        VL: VersionJsonInstanceLayout + Clone;
}

pub(super) fn instance_names_in<L, VL>(
    storage: &Storage<L>,
    root: &Path,
    version_layout: &VL,
) -> Result<Vec<String>>
where
    L: VersionJsonRootLayout,
    VL: VersionJsonInstanceLayout,
{
    let mut instances = Vec::new();
    for entry in root.read_dir()? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        instances.extend(
            storage
                .instance_exists(&name, version_layout)?
                .then_some(name),
        );
    }
    Ok(instances)
}

pub(super) fn instances_in<L, VL>(
    storage: &Storage<L>,
    root: &Path,
    version_layout: &VL,
) -> Result<Vec<Storage<VL, Storage<L>>>>
where
    L: VersionJsonRootLayout + Clone,
    VL: VersionJsonInstanceLayout + Clone,
{
    let mut instances = Vec::new();
    for entry in root.read_dir()? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        let instance_dir = helpers::instance_root(storage, name.as_ref())?;
        if helpers::instance_ready(&instance_dir, Some(&storage.path), version_layout)? {
            instances.push(Storage::with_parent(
                instance_dir,
                storage.clone(),
                version_layout.clone(),
            ));
        }
    }
    Ok(instances)
}
