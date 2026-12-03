//! Unified facade for the Elemental crates.
//!
//! Each module re-exports one workspace crate. The [`prelude`] module collects
//! the types used by a typical launcher integration.

#[cfg(feature = "addon")]
pub use elemental_addon as addon;
#[cfg(feature = "core")]
pub use elemental_core as core;
#[cfg(feature = "driver")]
pub use elemental_driver as driver;
#[cfg(feature = "infra")]
pub use elemental_infra as infra;
#[cfg(feature = "launcher")]
pub use elemental_launcher as launcher;
#[cfg(feature = "object")]
pub use elemental_object as object;
#[cfg(feature = "schema")]
pub use elemental_schema as schema;
#[cfg(feature = "shared")]
pub use elemental_shared as shared;

pub mod prelude {
    #[cfg(feature = "core")]
    pub use crate::core::{
        auth::{
            accounts::{Account, AccountId, offline::OfflineAccount},
            authorizers::{
                Authorizer,
                offline::{OFFLINE_AUTHORIZER_ID, OfflineAuthorizer},
            },
            credential::{Credential, CredentialKind},
            providers::{
                AccountProvider, TextureProvider, TypedAccountProvider, TypedTextureProvider,
                offline::OfflineAccountProvider,
            },
            texture::{Cape, ProfileTextures, Skin, SkinModel, TextureType},
        },
        launcher::command::LaunchCommand,
        minecraft::MinecraftVersionId,
        runtime::{
            RuntimeResolver, RuntimeValidationMode,
            distribution::Distribution,
            provider::{RuntimeProvider, RuntimeProviderList},
            providers::default_providers,
        },
    };

    #[cfg(all(feature = "core", feature = "http"))]
    pub use crate::core::http::{
        HttpClientConfig, HttpClientError, HttpRequestError, RequestBuilderExt, SwappableClient,
    };

    #[cfg(all(feature = "core", feature = "http"))]
    pub use crate::core::url::{
        Origin, OriginEndpoints, OriginError, OriginPolicy, OriginPolicyMap,
    };

    #[cfg(all(feature = "core", feature = "microsoft-auth"))]
    pub use crate::core::auth::{
        accounts::microsoft::MicrosoftAccount,
        authorizers::microsoft::{MICROSOFT_AUTHORIZER_ID, MicrosoftAuthorizer},
        providers::microsoft::MicrosoftAccountProvider,
    };

    #[cfg(feature = "yggdrasil-auth")]
    pub use crate::core::auth::{
        accounts::yggdrasil::{Links, Meta, ServerMeta, YggdrasilAccount, YggdrasilProfile},
        authorizers::yggdrasil::{YGGDRASIL_AUTHORIZER_ID, YggdrasilAuthorizer},
        providers::yggdrasil::YggdrasilAccountProvider,
    };

    #[cfg(feature = "driver")]
    pub use crate::driver::{
        catalog::{GameVersion, LoaderRelease},
        driver::DriverDescriptor,
        families::version_json::{
            BaseInstanceLayout, BaseRootLayout, GameStorage, InstanceStorage, SharedInstanceLayout,
            SharedRootLayout, UnisolatedInstanceLayout, VersionJsonInstanceLayout,
            VersionJsonRootLayout,
        },
        loader_version::LoaderVersionId,
    };

    #[cfg(feature = "infra")]
    pub use crate::infra::downloader::{DownloadProgress, DownloadSession, ElementalDownloader};

    #[cfg(feature = "addon")]
    pub use crate::addon::{
        Addon, AddonCatalogQuery, AddonCompatibility, AddonContext, AddonDescriptor,
        AddonLaunchArgs, AddonLaunchContext, AddonModify, AddonOrigin, AddonPatchMode,
        AddonPrepareOutput, AddonPrepareRequest, AddonRelease, CustomPatchAddon, InstalledAddon,
        JvmAgentAddon, MetadataPatch, MetadataPatchStepDiff, PatchMode, PatchModeSupport,
        PatchTrace,
    };

    #[cfg(feature = "addon-liteloader")]
    pub use crate::addon::{LITELOADER_ADDON_ID, LiteLoaderAddon};

    #[cfg(all(feature = "addon", feature = "yggdrasil-auth"))]
    pub use crate::addon::{
        AUTHLIB_INJECTOR_ADDON_ID, AuthlibInjector, AuthlibInjectorAddon, AuthlibInjectorSource,
    };

    #[cfg(feature = "launcher")]
    pub use crate::launcher::{
        AccountIndex, AccountListing, AccountRef, AccountRegistry, AccountStore, ActionScope,
        AddonRegistry, AddonSpec, DriverCatalog, DriverOrigins, DriverRegistration, DriverRegistry,
        DriverSpec, Instance, LaunchOptions, LaunchResolution, LaunchedInstance, Launcher,
        LauncherBuilder, PrepareStage, PreparedInstance, PreparedInstanceInfo,
        PreparedInstanceMetadata, QuickPlayOptions, RuntimeOptions,
    };
    #[cfg(all(feature = "launcher", feature = "yggdrasil-auth"))]
    pub use crate::launcher::{
        DEFAULT_YGGDRASIL_SITE_METADATA_TTL, YggdrasilSiteId, YggdrasilSiteIndex,
        YggdrasilSiteMetadata,
    };
}
