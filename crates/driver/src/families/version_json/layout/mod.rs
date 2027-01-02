use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

use elemental_core::storage::{
    Storage, StorageParent,
    layout::{Layout, Layoutable},
};

use super::resource::{VersionJsonInstanceResource, VersionJsonRootResource};

mod instance;
mod root;

#[derive(Debug, Clone, Default)]
pub struct BaseRootLayout;

/// Default version-isolated instance layout (`GameDir = version_root`).
#[derive(Debug, Clone, Default)]
pub struct BaseInstanceLayout;

/// Non-isolated (vanilla default) instance layout (`GameDir = game_root`).
///
/// Version artifacts (`Metadata`, `Jar`, `Natives`, `Elemental`) remain under
/// `<game_root>/versions/<id>`, while `GameDir` resolves to the parent game root.
#[derive(Debug, Clone, Default)]
pub struct UnisolatedInstanceLayout;

pub trait VersionJsonRootLayout: Layout<VersionJsonRootResource> {}

pub trait VersionJsonInstanceLayout: Layout<VersionJsonInstanceResource> {}

impl<L> VersionJsonRootLayout for L where L: Layout<VersionJsonRootResource> {}
impl<L> VersionJsonInstanceLayout for L where L: Layout<VersionJsonInstanceResource> {}

/// Type-erased [`VersionJsonRootLayout`] shared across driver and launcher boundaries.
#[derive(Clone)]
pub struct SharedRootLayout(Arc<dyn Layout<VersionJsonRootResource>>);

impl SharedRootLayout {
    pub fn new<L>(layout: L) -> Self
    where
        L: VersionJsonRootLayout + 'static,
    {
        Self(Arc::new(layout))
    }
}

impl Default for SharedRootLayout {
    fn default() -> Self {
        Self::new(BaseRootLayout)
    }
}

impl fmt::Debug for SharedRootLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SharedRootLayout")
            .field(&self.0.name())
            .finish()
    }
}

impl Layout<VersionJsonRootResource> for SharedRootLayout {
    fn get_resource(
        &self,
        root: &Path,
        parent: Option<&Path>,
        resource: &VersionJsonRootResource,
    ) -> Option<PathBuf> {
        self.0.get_resource(root, parent, resource)
    }

    fn name(&self) -> &'static str {
        self.0.name()
    }
}

/// Type-erased [`VersionJsonInstanceLayout`] shared across driver and launcher boundaries.
#[derive(Clone)]
pub struct SharedInstanceLayout(Arc<dyn Layout<VersionJsonInstanceResource>>);

impl SharedInstanceLayout {
    pub fn new<VL>(layout: VL) -> Self
    where
        VL: VersionJsonInstanceLayout + 'static,
    {
        Self(Arc::new(layout))
    }
}

impl Default for SharedInstanceLayout {
    fn default() -> Self {
        Self::new(BaseInstanceLayout)
    }
}

impl fmt::Debug for SharedInstanceLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SharedInstanceLayout")
            .field(&self.0.name())
            .finish()
    }
}

impl Layout<VersionJsonInstanceResource> for SharedInstanceLayout {
    fn get_resource(
        &self,
        root: &Path,
        parent: Option<&Path>,
        resource: &VersionJsonInstanceResource,
    ) -> Option<PathBuf> {
        self.0.get_resource(root, parent, resource)
    }

    fn name(&self) -> &'static str {
        self.0.name()
    }
}

/// Resolves game-root resources from either a [`GameStorage`] or an [`InstanceStorage`].
pub trait VersionJsonRootStorage {
    fn try_get_root_resource(
        &self,
        resource: VersionJsonRootResource,
    ) -> elemental_core::storage::Result<PathBuf>;
}

impl<L: VersionJsonRootLayout> VersionJsonRootStorage for Storage<L> {
    fn try_get_root_resource(
        &self,
        resource: VersionJsonRootResource,
    ) -> elemental_core::storage::Result<PathBuf> {
        self.try_get_resource(resource)
    }
}

impl<L, PL, PP> VersionJsonRootStorage for Storage<L, Storage<PL, PP>>
where
    PL: VersionJsonRootLayout,
    PP: StorageParent,
{
    fn try_get_root_resource(
        &self,
        resource: VersionJsonRootResource,
    ) -> elemental_core::storage::Result<PathBuf> {
        self.try_get_parent_resource(resource)
    }
}

pub type GameStorage = Storage<SharedRootLayout>;
pub type InstanceStorage = Storage<SharedInstanceLayout, GameStorage>;
