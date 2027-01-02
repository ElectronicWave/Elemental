use std::{
    fmt::Debug,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::storage::error::{Error, Result};

pub trait Layout<R>: Send + Sync {
    fn get_resource(&self, root: &Path, parent: Option<&Path>, resource: &R) -> Option<PathBuf>;

    fn name(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    fn try_get_resource(&self, root: &Path, parent: Option<&Path>, resource: R) -> Result<PathBuf>
    where
        R: Debug,
    {
        self.get_resource(root, parent, &resource)
            .ok_or_else(|| Error::ResourceNotFound {
                layout: self.name(),
                resource: format!("{resource:?}"),
                root: root.to_path_buf(),
            })
    }
}

pub trait Layoutable<L> {
    fn layout(&self) -> &L;
    fn root_path(&self) -> &Path;

    fn parent_path(&self) -> Option<&Path> {
        None
    }

    fn get_resource<R>(&self, resource: R) -> Option<PathBuf>
    where
        L: Layout<R>,
    {
        self.layout()
            .get_resource(self.root_path(), self.parent_path(), &resource)
    }

    fn try_get_resource<R>(&self, resource: R) -> Result<PathBuf>
    where
        L: Layout<R>,
        R: Debug,
    {
        self.layout()
            .try_get_resource(self.root_path(), self.parent_path(), resource)
    }

    fn get_existing_resource<R>(&self, resource: R) -> Option<PathBuf>
    where
        L: Layout<R>,
    {
        self.get_resource(resource).filter(|path| path.exists())
    }
}

impl Layout<()> for () {
    fn get_resource(
        &self,
        _root: &Path,
        _parent: Option<&Path>,
        _resource: &(),
    ) -> Option<PathBuf> {
        None
    }

    fn name(&self) -> &'static str {
        "empty"
    }
}

impl<R, L: Layout<R> + ?Sized> Layout<R> for &L {
    fn get_resource(&self, root: &Path, parent: Option<&Path>, resource: &R) -> Option<PathBuf> {
        (**self).get_resource(root, parent, resource)
    }

    fn name(&self) -> &'static str {
        (**self).name()
    }
}

impl<R, L: Layout<R> + ?Sized> Layout<R> for Arc<L> {
    fn get_resource(&self, root: &Path, parent: Option<&Path>, resource: &R) -> Option<PathBuf> {
        (**self).get_resource(root, parent, resource)
    }

    fn name(&self) -> &'static str {
        (**self).name()
    }
}
