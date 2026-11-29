use std::{collections::HashMap, sync::Arc};

#[cfg(feature = "microsoft-auth")]
use elemental_core::auth::providers::microsoft::MicrosoftAccountProvider;
#[cfg(feature = "yggdrasil-auth")]
use elemental_core::auth::providers::yggdrasil::YggdrasilAccountProvider;
use elemental_core::{
    auth::{
        accounts::Account,
        providers::{
            AccountProvider, TextureProvider, TypedAccountProvider, TypedTextureProvider,
            offline::OfflineAccountProvider,
        },
    },
    http::SwappableClient,
};
use serde::Serialize;

#[derive(Clone)]
struct RegisteredProvider {
    account: Arc<dyn AccountProvider>,
    textures: Option<Arc<dyn TextureProvider>>,
}

/// Maps stable authorizer IDs to the account providers they own.
#[derive(Clone)]
pub struct AccountRegistry {
    providers: HashMap<&'static str, RegisteredProvider>,
}

impl AccountRegistry {
    pub fn new(http_client: SwappableClient) -> Self {
        let registry = Self::empty().with(OfflineAccountProvider);
        #[cfg(feature = "microsoft-auth")]
        let registry = registry.with_textures(MicrosoftAccountProvider::new(http_client.clone()));
        #[cfg(feature = "yggdrasil-auth")]
        let registry = registry.with_textures(YggdrasilAccountProvider::new(http_client));
        #[cfg(not(any(feature = "microsoft-auth", feature = "yggdrasil-auth")))]
        let _ = http_client;
        registry
    }

    pub fn empty() -> Self {
        Self {
            providers: HashMap::new(),
        }
    }

    pub fn with<P>(mut self, provider: P) -> Self
    where
        P: TypedAccountProvider + 'static,
    {
        self.register(provider);
        self
    }

    pub fn register<P>(&mut self, provider: P)
    where
        P: TypedAccountProvider + 'static,
    {
        let id = TypedAccountProvider::authorizer_id(&provider);
        self.providers.insert(
            id,
            RegisteredProvider {
                account: Arc::new(provider),
                textures: None,
            },
        );
    }

    pub fn with_textures<P>(mut self, provider: P) -> Self
    where
        P: TypedTextureProvider + 'static,
    {
        self.register_with_textures(provider);
        self
    }

    pub fn register_with_textures<P>(&mut self, provider: P)
    where
        P: TypedTextureProvider + 'static,
    {
        let id = TypedAccountProvider::authorizer_id(&provider);
        let provider = Arc::new(provider);
        self.providers.insert(
            id,
            RegisteredProvider {
                account: Arc::clone(&provider) as Arc<dyn AccountProvider>,
                textures: Some(provider as Arc<dyn TextureProvider>),
            },
        );
    }

    pub(super) fn provider(&self, authorizer: &str) -> Option<&Arc<dyn AccountProvider>> {
        self.providers.get(authorizer).map(|entry| &entry.account)
    }

    pub(super) fn texture_provider(&self, authorizer: &str) -> Option<&Arc<dyn TextureProvider>> {
        self.providers
            .get(authorizer)
            .and_then(|entry| entry.textures.as_ref())
    }
}

impl Default for AccountRegistry {
    fn default() -> Self {
        Self::new(SwappableClient::default())
    }
}

struct SerializableAccount<'a>(&'a dyn Account);

impl Serialize for SerializableAccount<'_> {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        erased_serde::serialize(self.0, serializer)
    }
}

pub(super) fn encode_account(
    account: &dyn Account,
) -> std::result::Result<String, serde_json::Error> {
    serde_json::to_string(&SerializableAccount(account))
}
