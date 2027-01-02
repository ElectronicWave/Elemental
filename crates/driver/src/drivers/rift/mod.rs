use crate::{
    driver::ProfiledVersionJsonDriver,
    inspect::{LibraryPrefixSet, ProfileIdPattern},
};

pub(crate) const RIFT_PROFILE_ID: ProfileIdPattern = ProfileIdPattern::new("-rift-");
pub(crate) const RIFT_LIBRARY_MARKERS: LibraryPrefixSet =
    LibraryPrefixSet::new(&["org.dimdev:rift:", "com.github.Chocohead:Rift:"]);
pub(crate) const RIFT_VERSION_LIBRARIES: LibraryPrefixSet =
    LibraryPrefixSet::new(&["org.dimdev:rift:"]);
pub(crate) const RIFT_STALE_MARKERS: LibraryPrefixSet =
    LibraryPrefixSet::new(&["com.github.Chocohead:Rift:"]);

pub mod catalog;
pub mod driver;
pub mod source;

pub use catalog::RiftCatalog;
pub use source::{RiftEndpoints, RiftOrigin, RiftRelease, RiftSource};

pub fn endpoints() -> RiftEndpoints {
    RiftEndpoints::official()
}

pub fn source() -> RiftSource {
    RiftSource::default()
}

pub fn driver() -> ProfiledVersionJsonDriver {
    ProfiledVersionJsonDriver::new(RiftSource::default())
}

pub fn catalog() -> RiftCatalog {
    RiftCatalog::with_defaults()
}
