# elemental-driver

Catalog, inspect, prepare, and launch Minecraft distributions across vanilla and
modloader ecosystems.

`elemental-driver` turns upstream metadata into one normalized installation
model. It fetches Mojang, Fabric, Quilt, Forge-family, and legacy loader
manifests, resolves the files and arguments required by each distribution, and
exposes typed catalogs and drivers. The crate is independent of the high-level
instance lifecycle, so its catalogs and driver families can also be used
directly.

> [!NOTE]
> Driver selection is type-driven. Descriptors are stable identifiers used for
> display and persistence; they are not used to decide which implementation to
> run.

## Features

- Catalogs for Vanilla, Fabric, Legacy Fabric, Babric, Quilt, LiteLoader, Rift,
  Forge, NeoForge, Cleanroom, and Outlands.
- Separate `GameVersionCatalog` and `LoaderVersionCatalog` contracts.
- Direct, profiled, installer-driven, and RetroFutura installation families.
- A shared `Driver` trait for inspection, preparation, and loading.
- Local instance inspection with driver and loader-version detection.
- Configurable origins and mirror overrides for restricted networks.
- Typed Java runtime options and shared version JSON launch construction.
- A prepared version JSON view that exposes metadata, natives, and classpath
  without importing family traits.
- Shared version JSON layouts for game roots and individual instances.
- Selectable TLS backend through `tls-aws-lc` (default),
  `tls-rustls-no-provider`, `tls-native`, or `tls-native-vendored`.

## Installation

```toml
[dependencies]
anyhow = "1"
elemental-driver = "0.3"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Quick Start

### Game versions

List the Minecraft versions known to the Vanilla catalog:

```rust
use elemental_driver::{
    catalog::GameVersionCatalog,
    drivers::vanilla::catalog::VanillaCatalog,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let versions = VanillaCatalog::with_defaults().game_versions().await?;
    println!("{} game versions", versions.len());
    Ok(())
}
```

### Loader versions

Loader catalogs use `LoaderVersionCatalog`. Fabric exposes a flavor selector for
Legacy Fabric and Babric:

```rust
use elemental_core::minecraft::MinecraftVersionId;
use elemental_driver::{
    catalog::LoaderVersionCatalog,
    drivers::fabric::FabricFlavor,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let catalog = FabricFlavor::LegacyFabric.catalog();
    let game_version = MinecraftVersionId::from("1.12.2");
    let releases = catalog.loader_versions(&game_version).await?;
    println!("{} Legacy Fabric loader versions", releases.len());
    Ok(())
}
```

Forge-family catalogs use their spec constructors:

```rust
use elemental_core::minecraft::MinecraftVersionId;
use elemental_driver::{
    catalog::LoaderVersionCatalog,
    drivers::{cleanroom, forge, neoforge},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let game_version = MinecraftVersionId::from("1.20.1");
    let forge = forge::catalog().loader_versions(&game_version).await?;
    let neoforge = neoforge::catalog().loader_versions(&game_version).await?;
    let cleanroom = cleanroom::catalog()
        .loader_versions(&MinecraftVersionId::from("1.12.2"))
        .await?;

    println!(
        "{} Forge, {} NeoForge, {} Cleanroom releases",
        forge.len(),
        neoforge.len(),
        cleanroom.len()
    );
    Ok(())
}
```

## Driver Families

| Family | Drivers | Installation model |
| --- | --- | --- |
| Direct version JSON | Vanilla | Resolve Mojang metadata and install the client, libraries, and assets directly |
| Profiled version JSON | Fabric, Legacy Fabric, Babric, Quilt, LiteLoader, Rift | Merge a loader profile with the base Vanilla version |
| Installer-driven | Forge, NeoForge | Download and run a Maven installer, then apply its profile and processors |
| RetroFutura installer | Cleanroom, Outlands | Reuse an old base version while replacing its runtime through an installer |

Every driver implements the `Driver` trait for inspection. The family-specific
drivers add preparation, loading, and launch-command construction.

RetroFutura is the shared path for old Minecraft lines whose runtime is replaced
while the original game metadata remains the base. Cleanroom and Outlands are
two declarations of that model.

## Customization

### Override origins and mirrors

All remote endpoints are typed. Use the endpoint constructors when only the base
URLs change, or implement `Origin` when you need a new endpoint family.

```rust
use elemental_driver::{
    driver::ProfiledVersionJsonDriver,
    drivers::fabric::FABRIC_SPEC,
    families::meta_loader::{MetaLoaderEndpoints, MetaLoaderSource},
};

let endpoints = MetaLoaderEndpoints::with_overrides(
    &FABRIC_SPEC,
    "https://meta.example.com".to_owned(),
    "https://maven.example.com".to_owned(),
)?;
let driver = ProfiledVersionJsonDriver::new(MetaLoaderSource::new(endpoints));
```

`ProfiledVersionJsonDriver::new(...)` constructs the driver with the official
Vanilla source. For a complete Vanilla mirror, use `VanillaEndpoints::mirror(...)`,
wrap it in `VanillaSource::new(...)`, then call `.with_vanilla_source(...)`.

### Add a Meta-API loader

Fabric/Quilt-style Meta API loaders are purely data-driven via `MetaLoaderSpec`:

```rust
use elemental_driver::{
    descriptors::DriverDescriptor,
    driver::ProfiledVersionJsonDriver,
    families::{
        meta_loader::{MetaLoaderCatalog, MetaLoaderSpec},
        version_json::PASSTHROUGH_PROFILE_BEHAVIOR,
    },
    inspect::LibraryPrefixSet,
};

const MY_DRIVER: DriverDescriptor = DriverDescriptor {
    id: "myloader",
    name: "MyLoader",
};
const MY_ORIGINS: &[&str] = &["https://meta.example.com", "https://maven.example.com"];
const MY_LIBRARIES: LibraryPrefixSet = LibraryPrefixSet::new(&["com.example:myloader:"]);

pub const MY_SPEC: MetaLoaderSpec = MetaLoaderSpec {
    descriptor: MY_DRIVER,
    family_name: "myloader",
    api_version: "v2",
    meta_origin: "https://meta.example.com",
    maven_origin: "https://maven.example.com",
    known_origins: MY_ORIGINS,
    profile_id_prefix: "myloader-",
    loader_libraries: MY_LIBRARIES,
    merge_behavior: &PASSTHROUGH_PROFILE_BEHAVIOR,
    metadata_filter: None,
};

let driver = ProfiledVersionJsonDriver::for_meta_loader(&MY_SPEC);
let catalog = MetaLoaderCatalog::for_spec(&MY_SPEC);
```

### Add a custom profiled loader

When a loader merges a `ProfileJson` with base Vanilla metadata using a custom
remote protocol (like Rift), implement `ProfiledVersionJsonFamily` on your
source and wrap it in the non-generic `ProfiledVersionJsonDriver`:

```rust
use async_trait::async_trait;
use elemental_core::minecraft::MinecraftVersionId;
use elemental_driver::{
    driver::{DriverDescriptor, ProfiledVersionJsonDriver, ProfiledVersionJsonFamily},
    drivers::vanilla::source::VanillaSource,
    error::Result,
    families::version_json::{VanillaFallbackRemoteResolver, VersionJsonRemoteResolver},
    inspect::{LibraryPrefixSet, ProfileIdPattern, ProfiledDriverIdentity},
    loader_version::LoaderVersionId,
};
use elemental_schema::fabric::ProfileJson;

const MY_DRIVER: DriverDescriptor = DriverDescriptor {
    id: "myloader",
    name: "MyLoader",
};
const MY_LIBRARIES: LibraryPrefixSet =
    LibraryPrefixSet::new(&["com.example:myloader:"]);
const MY_IDENTITY: ProfiledDriverIdentity = ProfiledDriverIdentity::new(
    MY_DRIVER,
    MY_LIBRARIES,
    MY_LIBRARIES,
    ProfileIdPattern::new("-myloader-"),
);

#[derive(Debug, Clone)]
struct MySource { /* HTTP client + endpoints */ }

#[async_trait]
impl ProfiledVersionJsonFamily for MySource {
    fn descriptor(&self) -> DriverDescriptor {
        MY_DRIVER
    }

    fn identity(&self) -> Option<ProfiledDriverIdentity> {
        Some(MY_IDENTITY)
    }

    fn remote_resolver(
        &self,
        vanilla_source: &VanillaSource,
    ) -> Box<dyn VersionJsonRemoteResolver> {
        Box::new(VanillaFallbackRemoteResolver::for_known_origins(
            "myloader",
            vanilla_source.endpoints().clone(),
            self.origin_endpoints(),
        ))
    }

    async fn profile(
        &self,
        game_version: &MinecraftVersionId,
        loader_version: &LoaderVersionId,
    ) -> Result<ProfileJson> {
        self.fetch_profile_json(game_version.as_str(), loader_version.as_str())
            .await
    }
}

let driver = ProfiledVersionJsonDriver::new(source);
```

For non-standard upstream URL rewrites, implement `UpstreamUrlRewriter` and pass
it to `VanillaFallbackRemoteResolver::new(...)`. Use
`ProfileIdPattern::loader_prefixed(...)` when the installed profile id is
`<loader-prefix><version>` instead of `<game>-<loader>-<version>`.

### Add an installer loader

For Maven-published installers, declare a static `MavenInstallerSpec` and pass
it to the non-generic installer types:

```rust
let endpoints = MavenEndpoints::official(&MY_SPEC);
let source = InstallerMavenSource::official(&MY_SPEC);
let driver = InstallerFamilyDriver::for_spec(&MY_SPEC);
let catalog = InstallerMavenCatalog::for_spec(&MY_SPEC);
```

For a loader that replaces the runtime of an old Minecraft version, build a
`MavenInstallerSpec` with `retrofutura_spec(RetroFuturaLine { ... })` (the same
declaration used by Cleanroom and Outlands).

### Add a fully custom driver

If a loader does not fit any shared family, implement `Driver` directly:

```rust
use async_trait::async_trait;
use elemental_driver::{
    driver::{Driver, DriverDescriptor, InstanceProbe, InstalledDriver, PrepareRequest, ResolvedDriverPlan},
    error::Result,
};

const MY_DRIVER: DriverDescriptor = DriverDescriptor {
    id: "mydriver",
    name: "MyDriver",
};

struct MyDriver;

#[async_trait]
impl Driver for MyDriver {
    fn descriptor(&self) -> DriverDescriptor {
        MY_DRIVER
    }

    async fn inspect(&self, probe: &InstanceProbe) -> Result<Option<InstalledDriver>> {
        let Some(_metadata) = &probe.metadata else {
            return Ok(None);
        };

        // Match loader-specific metadata and return InstalledDriver::version_json(...).
        Ok(None)
    }

    async fn resolve(&self, _request: &PrepareRequest<'_>) -> Result<ResolvedDriverPlan> {
        // Resolve metadata and remote resolver; Driver::prepare executes the plan.
        todo!()
    }
}
```

Custom drivers can be passed directly to `InstalledInstance::detect()` or
`inspect_instances()`. A driver that supports preparation must also implement
`prepare` and `load_prepared`; most loaders should use the shared vanilla,
profiled, or installer families instead of implementing those operations
directly. `elemental-launcher` intentionally uses a closed, typed `DriverSpec`;
exposing a custom driver through the high-level launcher requires adding a
`DriverSpec` variant, a descriptor, and a matching `resolve_driver` arm.

## Modules

| Module | Contents |
| --- | --- |
| `catalog` | `GameVersionCatalog`, `LoaderVersionCatalog`, `GameVersion`, and `LoaderRelease` |
| `descriptors` | Stable driver identifiers and display names |
| `driver` | `DriverDescriptor`, `InstalledDriver`, `InstanceProbe`, `InstalledInstance`, shared driver adapters, and the `Driver` trait |
| `drivers` | Per-loader catalogs, sources, drivers, configs, and prepared state |
| `families` | Shared version JSON, Meta-API (`MetaLoaderCatalog`), installer (`InstallerMavenCatalog`), processor, and RetroFutura implementation families |
| `inspect` | Installed-driver metadata, library markers, and profile identity patterns |
| `loader_version` | The typed `LoaderVersionId` |
| `url` | `Origin` and `OriginPolicy` primitives |

## Core Concepts

### Catalogs

`GameVersionCatalog::game_versions()` returns the game versions known to a
source. `LoaderVersionCatalog::loader_versions(&game_version)` returns the
loader releases for one game version. `LoaderRelease` carries the typed game and
loader versions plus optional upstream metadata such as stability, channel, and
publication time.

`MetaLoaderCatalog` handles Fabric/Quilt-style Meta APIs from a static `MetaLoaderSpec`.
`InstallerMavenCatalog` handles installer-driven Maven metadata from a static `MavenInstallerSpec`.

> [!NOTE]
> NeoForge game versions are inferred from the loader version naming. The
> installer profile remains the authoritative source when preparing an
> instance.

### Origins and mirrors

Every remote family declares typed origins. `OriginPolicy` rewrites upstream
URLs to configured overrides without changing the rest of the metadata.

- `VanillaEndpoints::mirror(...)` overrides all five Mojang origins at once.
- Meta-API endpoints (`MetaLoaderEndpoints`) support `OriginPolicy` and explicit overrides via `with_overrides(...)`.
- Installer-driven sources expose Maven and installer endpoints.

This keeps mirror support in the source layer instead of spreading URL logic
through drivers.

### Inspection

`InstanceProbe` reads local version metadata. `InstalledInstance::detect()` and
`detect_all()` test available drivers and return the matching descriptor, loader
version, and game version. `detect_all()` returns each instance result
independently instead of aborting the whole scan, so one malformed installation
does not hide the others. `ProfiledDriverIdentity` describes how a family
recognizes its marker libraries, profile ids, and loader versions. The
high-level launcher uses the same inspection path when reopening an existing
instance.

More specific drivers should be inspected before Vanilla, because a modded
installation still contains valid Minecraft metadata.

### Launch configuration

Launch command construction lives in `elemental_driver::launch` and is shared
by every driver, including installer-driven families. The driver layer only
defines `RuntimeOptions`, which controls runtime selection, an optional
explicit `Distribution`, and strict or disabled validation. Installer drivers
also use it while running client processors.

Host-facing launch options (launcher branding, client ID, resolution,
quick-play targets, and extra arguments) belong to `elemental-launcher`.
`VersionJsonLaunchBuilder` remains a driver implementation detail; hosts should
use `Launcher::build_launch_command()` instead of depending on it directly.

Both installer and version JSON drivers expose a prepared version JSON
instance, so launch construction does not branch on the driver family.

## Related Crates

- [elemental-core](https://github.com/ElectronicWave/Elemental/blob/main/crates/core/README.md)
  provides storage, runtime, authentication, and process primitives.
- [elemental-infra](https://github.com/ElectronicWave/Elemental/blob/main/crates/infra/README.md)
  provides the downloader used during installation.
- [elemental-schema](https://github.com/ElectronicWave/Elemental/blob/main/crates/schema/README.md)
  defines the upstream manifest models.
- [elemental-launcher](https://github.com/ElectronicWave/Elemental/blob/main/crates/launcher/README.md)
  exposes the high-level instance lifecycle built on these drivers.
- [elemental-kit](https://github.com/ElectronicWave/Elemental/blob/main/README.md#the-elemental-kit-facade)
  re-exports this crate behind the `driver` feature.
