use std::{fmt, sync::Arc};

use elemental_core::http::SwappableClient;
#[cfg(feature = "driver-babric")]
use elemental_driver::descriptors::BABRIC_DRIVER;
#[cfg(feature = "driver-cleanroom")]
use elemental_driver::descriptors::CLEANROOM_DRIVER;
#[cfg(feature = "driver-fabric")]
use elemental_driver::descriptors::FABRIC_DRIVER;
#[cfg(feature = "driver-forge")]
use elemental_driver::descriptors::FORGE_DRIVER;
#[cfg(feature = "driver-legacyfabric")]
use elemental_driver::descriptors::LEGACY_FABRIC_DRIVER;
#[cfg(feature = "driver-neoforge")]
use elemental_driver::descriptors::NEOFORGE_DRIVER;
#[cfg(feature = "driver-outlands")]
use elemental_driver::descriptors::OUTLANDS_DRIVER;
#[cfg(feature = "driver-quilt")]
use elemental_driver::descriptors::QUILT_DRIVER;
#[cfg(feature = "driver-rift")]
use elemental_driver::descriptors::RIFT_DRIVER;
#[cfg(any(
    feature = "driver-forge",
    feature = "driver-cleanroom",
    feature = "driver-outlands",
    feature = "driver-neoforge"
))]
use elemental_driver::driver::InstallerFamilyDriver;
#[cfg(any(
    feature = "driver-fabric",
    feature = "driver-legacyfabric",
    feature = "driver-babric",
    feature = "driver-quilt",
    feature = "driver-rift"
))]
use elemental_driver::driver::ProfiledVersionJsonDriver;
#[cfg(any(
    feature = "driver-forge",
    feature = "driver-cleanroom",
    feature = "driver-outlands",
    feature = "driver-neoforge"
))]
use elemental_driver::families::installer::{
    InstallerMavenCatalog, InstallerMavenSource, MavenEndpoints, MavenInstallerSpec,
};
#[cfg(any(
    feature = "driver-fabric",
    feature = "driver-legacyfabric",
    feature = "driver-babric",
    feature = "driver-quilt"
))]
use elemental_driver::families::meta_loader::{
    MetaLoaderCatalog, MetaLoaderEndpoints, MetaLoaderSource, MetaLoaderSpec,
};
use elemental_driver::{
    descriptors::VANILLA_DRIVER,
    driver::{Driver, DriverDescriptor},
    drivers::vanilla::source::{VanillaEndpoints, VanillaSource},
};

use crate::{
    catalog::DriverCatalog,
    error::{Error, Result},
    origin::DriverOrigins,
};

#[cfg(feature = "driver-cleanroom")]
use elemental_driver::drivers::cleanroom::CLEANROOM_SPEC;
#[cfg(feature = "driver-babric")]
use elemental_driver::drivers::fabric::BABRIC_SPEC;
#[cfg(feature = "driver-fabric")]
use elemental_driver::drivers::fabric::FABRIC_SPEC;
#[cfg(feature = "driver-legacyfabric")]
use elemental_driver::drivers::fabric::LEGACY_FABRIC_SPEC;
#[cfg(feature = "driver-forge")]
use elemental_driver::drivers::forge::FORGE_SPEC;
#[cfg(feature = "driver-neoforge")]
use elemental_driver::drivers::neoforge::NEOFORGE_SPEC;
#[cfg(feature = "driver-outlands")]
use elemental_driver::drivers::outlands::OUTLANDS_SPEC;
#[cfg(feature = "driver-quilt")]
use elemental_driver::drivers::quilt::QUILT_SPEC;
#[cfg(feature = "driver-rift")]
use elemental_driver::drivers::rift::{RiftCatalog, RiftEndpoints, RiftSource};
use elemental_driver::drivers::vanilla::{catalog::VanillaCatalog, driver::VanillaDriver};

/// A third-party driver added to a [`crate::Launcher`].
///
/// The launcher keeps the driver instance, so the driver must be safe to share
/// and must not depend on mutable per-call state.
#[derive(Clone)]
pub struct DriverRegistration {
    descriptor: DriverDescriptor,
    driver: Arc<dyn Driver>,
    catalog: DriverCatalog,
}

impl DriverRegistration {
    /// Creates a registration for a driver that is not built into Elemental.
    pub fn new(
        descriptor: DriverDescriptor,
        driver: Arc<dyn Driver>,
        catalog: DriverCatalog,
    ) -> Self {
        Self {
            descriptor,
            driver,
            catalog,
        }
    }

    pub fn descriptor(&self) -> DriverDescriptor {
        self.descriptor
    }

    pub(crate) fn driver(&self) -> Arc<dyn Driver> {
        Arc::clone(&self.driver)
    }
}

impl fmt::Debug for DriverRegistration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DriverRegistration")
            .field("descriptor", &self.descriptor)
            .finish_non_exhaustive()
    }
}

/// Built-in and third-party drivers known to a [`crate::Launcher`].
#[derive(Clone, Debug)]
pub struct DriverRegistry {
    custom: Vec<DriverRegistration>,
    http_client: SwappableClient,
}

impl DriverRegistry {
    pub(crate) fn new(http_client: SwappableClient) -> Self {
        Self {
            custom: Vec::new(),
            http_client,
        }
    }

    /// Returns third-party drivers first, then built-in drivers in detection order.
    pub fn descriptors(&self) -> impl Iterator<Item = DriverDescriptor> + '_ {
        self.custom
            .iter()
            .map(DriverRegistration::descriptor)
            .chain(
                BUILTIN_DRIVERS
                    .iter()
                    .map(|registration| registration.descriptor),
            )
    }

    /// Returns the version catalog for a built-in or registered driver.
    pub fn catalog(&self, descriptor: DriverDescriptor) -> Result<DriverCatalog> {
        if let Some(registration) = self
            .custom
            .iter()
            .find(|registration| registration.descriptor() == descriptor)
        {
            return Ok(registration.catalog.clone());
        }

        Ok(builtin_registration(descriptor)
            .ok_or_else(|| builtin_unsupported(descriptor))?
            .driver
            .catalog(descriptor, &self.http_client))
    }

    pub(crate) fn driver(
        &self,
        descriptor: DriverDescriptor,
        origins: &DriverOrigins,
    ) -> Result<Arc<dyn Driver>> {
        if let Some(registration) = self
            .custom
            .iter()
            .find(|registration| registration.descriptor() == descriptor)
        {
            return Ok(registration.driver());
        }

        let registration =
            builtin_registration(descriptor).ok_or_else(|| builtin_unsupported(descriptor))?;
        Ok(Arc::from(registration.driver.build(
            descriptor,
            origins,
            &self.http_client,
        )))
    }

    pub(crate) fn register(&mut self, registration: DriverRegistration) -> Result<()> {
        let descriptor = registration.descriptor();
        if builtin_registration(descriptor).is_some()
            || self
                .custom
                .iter()
                .any(|registered| registered.descriptor() == descriptor)
        {
            return Err(Error::DriverAlreadyRegistered {
                id: descriptor.id.to_string(),
            });
        }

        self.custom.push(registration);
        Ok(())
    }
}

pub(crate) struct BuiltinDriverRegistration {
    pub(crate) descriptor: DriverDescriptor,
    pub(crate) driver: BuiltinDriver,
}

#[derive(Clone, Copy)]
pub(crate) enum BuiltinDriver {
    Vanilla,
    #[cfg(any(
        feature = "driver-fabric",
        feature = "driver-legacyfabric",
        feature = "driver-babric",
        feature = "driver-quilt"
    ))]
    MetaLoader(&'static MetaLoaderSpec),
    #[cfg(feature = "driver-rift")]
    Rift,
    #[cfg(any(
        feature = "driver-forge",
        feature = "driver-cleanroom",
        feature = "driver-outlands",
        feature = "driver-neoforge"
    ))]
    Installer(&'static MavenInstallerSpec),
}

impl BuiltinDriver {
    pub(crate) fn catalog(
        &self,
        descriptor: DriverDescriptor,
        http_client: &SwappableClient,
    ) -> DriverCatalog {
        match self {
            Self::Vanilla => DriverCatalog::game_only(
                descriptor,
                VanillaCatalog::new(
                    VanillaSource::new(VanillaEndpoints::default())
                        .with_http_client(http_client.clone()),
                ),
            ),
            #[cfg(any(
                feature = "driver-fabric",
                feature = "driver-legacyfabric",
                feature = "driver-babric",
                feature = "driver-quilt"
            ))]
            Self::MetaLoader(spec) => {
                DriverCatalog::loader(descriptor, meta_loader_catalog(spec, http_client))
            }
            #[cfg(feature = "driver-rift")]
            Self::Rift => DriverCatalog::loader(
                descriptor,
                RiftCatalog::new(
                    RiftSource::new(RiftEndpoints::default()).with_http_client(http_client.clone()),
                ),
            ),
            #[cfg(any(
                feature = "driver-forge",
                feature = "driver-cleanroom",
                feature = "driver-outlands",
                feature = "driver-neoforge"
            ))]
            Self::Installer(spec) => {
                DriverCatalog::loader(descriptor, installer_catalog(spec, http_client))
            }
        }
    }

    pub(crate) fn build(
        &self,
        descriptor: DriverDescriptor,
        origins: &DriverOrigins,
        http_client: &SwappableClient,
    ) -> Box<dyn Driver> {
        let _ = descriptor;
        match self {
            Self::Vanilla => Box::new(VanillaDriver::new(origins.vanilla_source(http_client))),
            #[cfg(any(
                feature = "driver-fabric",
                feature = "driver-legacyfabric",
                feature = "driver-babric",
                feature = "driver-quilt"
            ))]
            Self::MetaLoader(spec) => Box::new(meta_loader_driver(origins, http_client, spec)),
            #[cfg(feature = "driver-rift")]
            Self::Rift => {
                let policy = origins.policy_for(descriptor);
                Box::new(
                    ProfiledVersionJsonDriver::new(
                        RiftSource::new(RiftEndpoints::new(policy))
                            .with_http_client(http_client.clone()),
                    )
                    .with_vanilla_source(origins.vanilla_source(http_client)),
                )
            }
            #[cfg(any(
                feature = "driver-forge",
                feature = "driver-cleanroom",
                feature = "driver-outlands",
                feature = "driver-neoforge"
            ))]
            Self::Installer(spec) => Box::new(installer_driver(origins, http_client, spec)),
        }
    }
}

#[cfg(any(
    feature = "driver-fabric",
    feature = "driver-legacyfabric",
    feature = "driver-babric",
    feature = "driver-quilt"
))]
fn meta_loader_catalog(
    spec: &'static MetaLoaderSpec,
    http_client: &SwappableClient,
) -> MetaLoaderCatalog {
    MetaLoaderCatalog::new(
        MetaLoaderSource::new(MetaLoaderEndpoints::official(spec))
            .with_http_client(http_client.clone()),
    )
}

#[cfg(any(
    feature = "driver-fabric",
    feature = "driver-legacyfabric",
    feature = "driver-babric",
    feature = "driver-quilt"
))]
fn meta_loader_driver(
    origins: &DriverOrigins,
    http_client: &SwappableClient,
    spec: &'static MetaLoaderSpec,
) -> ProfiledVersionJsonDriver {
    ProfiledVersionJsonDriver::new(
        MetaLoaderSource::new(MetaLoaderEndpoints::new(
            spec,
            origins.policy_for(spec.descriptor()),
        ))
        .with_http_client(http_client.clone()),
    )
    .with_vanilla_source(origins.vanilla_source(http_client))
}

#[cfg(any(
    feature = "driver-forge",
    feature = "driver-cleanroom",
    feature = "driver-outlands",
    feature = "driver-neoforge"
))]
fn installer_catalog(
    spec: &'static MavenInstallerSpec,
    http_client: &SwappableClient,
) -> InstallerMavenCatalog {
    InstallerMavenCatalog::new(
        InstallerMavenSource::new(MavenEndpoints::official(spec))
            .with_http_client(http_client.clone()),
    )
}

#[cfg(any(
    feature = "driver-forge",
    feature = "driver-cleanroom",
    feature = "driver-outlands",
    feature = "driver-neoforge"
))]
fn installer_driver(
    origins: &DriverOrigins,
    http_client: &SwappableClient,
    spec: &'static MavenInstallerSpec,
) -> InstallerFamilyDriver {
    InstallerFamilyDriver::new(
        InstallerMavenSource::new(MavenEndpoints::new(
            spec,
            origins.policy_for(spec.descriptor()),
        ))
        .with_http_client(http_client.clone()),
    )
    .with_vanilla_source(origins.vanilla_source(http_client))
}

/// Built-in drivers in instance-detection order.
pub(crate) const BUILTIN_DRIVERS: &[BuiltinDriverRegistration] = &[
    #[cfg(feature = "driver-fabric")]
    BuiltinDriverRegistration {
        descriptor: FABRIC_DRIVER,
        driver: BuiltinDriver::MetaLoader(&FABRIC_SPEC),
    },
    #[cfg(feature = "driver-legacyfabric")]
    BuiltinDriverRegistration {
        descriptor: LEGACY_FABRIC_DRIVER,
        driver: BuiltinDriver::MetaLoader(&LEGACY_FABRIC_SPEC),
    },
    #[cfg(feature = "driver-babric")]
    BuiltinDriverRegistration {
        descriptor: BABRIC_DRIVER,
        driver: BuiltinDriver::MetaLoader(&BABRIC_SPEC),
    },
    #[cfg(feature = "driver-quilt")]
    BuiltinDriverRegistration {
        descriptor: QUILT_DRIVER,
        driver: BuiltinDriver::MetaLoader(&QUILT_SPEC),
    },
    #[cfg(feature = "driver-rift")]
    BuiltinDriverRegistration {
        descriptor: RIFT_DRIVER,
        driver: BuiltinDriver::Rift,
    },
    #[cfg(feature = "driver-forge")]
    BuiltinDriverRegistration {
        descriptor: FORGE_DRIVER,
        driver: BuiltinDriver::Installer(&FORGE_SPEC),
    },
    #[cfg(feature = "driver-cleanroom")]
    BuiltinDriverRegistration {
        descriptor: CLEANROOM_DRIVER,
        driver: BuiltinDriver::Installer(&CLEANROOM_SPEC),
    },
    #[cfg(feature = "driver-outlands")]
    BuiltinDriverRegistration {
        descriptor: OUTLANDS_DRIVER,
        driver: BuiltinDriver::Installer(&OUTLANDS_SPEC),
    },
    #[cfg(feature = "driver-neoforge")]
    BuiltinDriverRegistration {
        descriptor: NEOFORGE_DRIVER,
        driver: BuiltinDriver::Installer(&NEOFORGE_SPEC),
    },
    BuiltinDriverRegistration {
        descriptor: VANILLA_DRIVER,
        driver: BuiltinDriver::Vanilla,
    },
];

pub(crate) fn builtin_registration(
    descriptor: DriverDescriptor,
) -> Option<&'static BuiltinDriverRegistration> {
    BUILTIN_DRIVERS
        .iter()
        .find(|registration| registration.descriptor == descriptor)
}

pub(crate) fn builtin_unsupported(descriptor: DriverDescriptor) -> Error {
    Error::UnsupportedDriver {
        id: descriptor.id.to_string(),
    }
}

#[cfg(all(test, feature = "driver-all"))]
mod tests {
    use elemental_driver::descriptors::ALL_DRIVERS;

    use super::*;

    #[test]
    fn builtin_registry_matches_driver_detection_order() {
        let registered = BUILTIN_DRIVERS
            .iter()
            .map(|registration| registration.descriptor)
            .collect::<Vec<_>>();

        assert_eq!(registered, ALL_DRIVERS);
    }
}
