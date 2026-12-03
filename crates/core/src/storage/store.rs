use std::path::{Path, PathBuf};

use tokio::fs::create_dir_all;

use crate::storage::{
    error::{Error, Result},
    layout::{Layout, Layoutable},
};

pub trait StorageParent {
    fn parent_path(&self) -> Option<&Path>;
}

impl StorageParent for () {
    fn parent_path(&self) -> Option<&Path> {
        None
    }
}

impl<PL, PP> StorageParent for Storage<PL, PP> {
    fn parent_path(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Debug, Clone)]
pub struct Storage<L, P = ()> {
    pub path: PathBuf,
    pub parent: P,
    pub layout: L,
}

impl<L> Storage<L> {
    pub fn new<P: AsRef<Path>>(path: P, layout: L) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            parent: (),
            layout,
        }
    }
}

impl<L, P> Storage<L, P> {
    pub fn with_parent(path: PathBuf, parent: P, layout: L) -> Self {
        Self {
            path,
            parent,
            layout,
        }
    }

    pub fn with_layout<NL>(&self, layout: NL) -> Storage<NL, P>
    where
        P: Clone,
    {
        Storage {
            path: self.path.clone(),
            parent: self.parent.clone(),
            layout,
        }
    }

    pub fn name(&self) -> Option<String> {
        self.path
            .file_name()
            .and_then(|n| n.to_str().map(|s| s.to_string()))
    }

    pub fn display_name(&self) -> String {
        self.name().unwrap_or_else(|| {
            self.path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| self.path.display().to_string())
        })
    }

    pub async fn ensure_root(&self) -> Result<()> {
        create_dir_all(&self.path)
            .await
            .map_err(|source| Error::Io {
                operation: "create storage directory",
                path: self.path.clone(),
                source,
            })?;
        Ok(())
    }

    pub fn scope<NL>(&self, relative: impl AsRef<Path>, layout: NL) -> Storage<NL, Self>
    where
        Self: Clone,
    {
        Storage::with_parent(self.path.join(relative), self.clone(), layout)
    }
}

impl<L, PL, PP: StorageParent> Storage<L, Storage<PL, PP>> {
    pub fn parent_root_path(&self) -> &Path {
        &self.parent.path
    }

    pub fn get_parent_resource<R>(&self, resource: R) -> Option<PathBuf>
    where
        PL: Layout<R>,
    {
        self.parent.get_resource(resource)
    }

    pub fn try_get_parent_resource<R>(&self, resource: R) -> Result<PathBuf>
    where
        PL: Layout<R>,
        R: std::fmt::Debug,
    {
        self.parent.try_get_resource(resource)
    }
}

impl<L, P: StorageParent> Layoutable<L> for Storage<L, P> {
    fn layout(&self) -> &L {
        &self.layout
    }

    fn root_path(&self) -> &Path {
        &self.path
    }

    fn parent_path(&self) -> Option<&Path> {
        self.parent.parent_path()
    }
}
