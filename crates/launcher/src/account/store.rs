#[cfg(feature = "yggdrasil-auth")]
use std::{collections::HashSet, time::Duration};
use std::{io::ErrorKind, path::PathBuf, sync::Arc};

#[cfg(feature = "yggdrasil-auth")]
use elemental_core::auth::accounts::yggdrasil::YGGDRASIL_AUTHORIZER_ID;
use elemental_core::{
    auth::{
        Error as AuthError,
        accounts::{Account, AccountId},
        authorizers::Authorizer,
        providers::{AccountProvider, TextureProvider},
        texture::{ProfileTextures, SkinModel},
    },
    http::SwappableClient,
};
use elemental_shared::{
    migrator::NoMigrator, persistor::json_persistor, scope::Scope, store::Store,
};

#[cfg(feature = "yggdrasil-auth")]
use super::sites::{
    DEFAULT_YGGDRASIL_SITE_METADATA_TTL, YggdrasilSiteId, YggdrasilSiteMetadata, YggdrasilSiteStore,
};
use super::{
    index::{ACCOUNT_INDEX_VERSION, AccountIndex, AccountIndexStore, AccountRef},
    registry::AccountRegistry,
};
use crate::error::{Error, Result};

pub struct AccountStore {
    scope: Scope,
    index: AccountIndexStore,
    #[cfg(feature = "yggdrasil-auth")]
    sites: YggdrasilSiteStore,
    #[cfg(feature = "yggdrasil-auth")]
    site_metadata_ttl: Duration,
    #[cfg(feature = "yggdrasil-auth")]
    http_client: SwappableClient,
    registry: AccountRegistry,
}

/// Loadable accounts together with index entries that reference an unregistered
/// authorizer.
pub struct AccountListing {
    pub accounts: Vec<Box<dyn Account>>,
    pub unsupported: Vec<AccountRef>,
}

impl AccountStore {
    pub async fn open(scope: Scope) -> Result<Self> {
        Self::open_with_http_client(scope, SwappableClient::default()).await
    }

    pub async fn open_with_http_client(scope: Scope, http_client: SwappableClient) -> Result<Self> {
        let registry = AccountRegistry::new(http_client.clone());
        Self::with_registry(scope, http_client, registry).await
    }

    pub async fn with_registry(
        scope: Scope,
        http_client: SwappableClient,
        registry: AccountRegistry,
    ) -> Result<Self> {
        let index = Store::load(
            NoMigrator,
            json_persistor("accounts/index".to_owned(), scope.clone()),
            ACCOUNT_INDEX_VERSION,
        )
        .await?;
        #[cfg(feature = "yggdrasil-auth")]
        let sites = YggdrasilSiteStore::open(scope.clone()).await?;
        #[cfg(not(feature = "yggdrasil-auth"))]
        let _ = http_client;

        Ok(Self {
            scope,
            index,
            #[cfg(feature = "yggdrasil-auth")]
            sites,
            #[cfg(feature = "yggdrasil-auth")]
            site_metadata_ttl: DEFAULT_YGGDRASIL_SITE_METADATA_TTL,
            #[cfg(feature = "yggdrasil-auth")]
            http_client,
            registry,
        })
    }

    #[cfg(feature = "yggdrasil-auth")]
    pub fn with_site_metadata_ttl(mut self, ttl: Duration) -> Self {
        self.site_metadata_ttl = ttl;
        self
    }

    pub async fn index(&self) -> AccountIndex {
        self.index.cloned().await
    }

    fn provider(
        &self,
        account_id: AccountId,
        authorizer: &str,
    ) -> Result<&Arc<dyn AccountProvider>> {
        self.registry
            .provider(authorizer)
            .ok_or_else(|| Error::UnknownAuthorizer {
                account_id,
                authorizer: authorizer.to_owned(),
            })
    }

    fn texture_provider(
        &self,
        account: &dyn Account,
        operation: &'static str,
    ) -> Result<&Arc<dyn TextureProvider>> {
        self.registry
            .texture_provider(account.authorizer_id())
            .ok_or_else(|| Error::Auth(AuthError::TextureUnsupported { operation }))
    }

    pub async fn save(&self, account: &dyn Account) -> Result<()> {
        let account_id = account.account_id();
        let reference = AccountRef {
            account_id,
            authorizer: account.authorizer_id().to_owned(),
        };
        let provider = self.provider(reference.account_id, &reference.authorizer)?;
        let data = provider.encode(account).map_err(|error| match error {
            AuthError::AccountEncode { source } => Error::AccountEncode {
                account_id: reference.account_id,
                authorizer: reference.authorizer.clone(),
                source,
            },
            other => Error::Auth(other),
        })?;
        let path = self.account_path(&reference).await?;
        tokio::fs::write(path, data).await?;
        self.index.set(|index| index.upsert(reference)).await?;
        #[cfg(feature = "yggdrasil-auth")]
        match account_site(account) {
            Some(site) => self.sites.link_account(account_id, site).await?,
            None => self.sites.unlink_account(account_id).await?,
        }
        Ok(())
    }

    /// Runs an authorizer and persists the resulting account.
    ///
    /// Selecting the account is left to the caller so a failed sign-in never
    /// changes the currently selected account.
    pub async fn sign_in<A>(&self, authorizer: &A) -> Result<A::Account>
    where
        A: Authorizer,
    {
        let account = authorizer.authorize().await?;
        self.save(&account).await?;
        #[cfg(feature = "yggdrasil-auth")]
        if let Some(site) = account_site(&account) {
            self.sites.refresh(&site, &self.http_client).await?;
        }
        Ok(account)
    }

    pub async fn remove(&self, account_id: AccountId) -> Result<()> {
        let reference = self.reference(account_id).await?;
        let path = self.account_path(&reference).await?;
        tokio::fs::remove_file(path).await?;

        self.index.set(|index| index.remove(account_id)).await?;
        #[cfg(feature = "yggdrasil-auth")]
        {
            self.sites.unlink_account(account_id).await?;
            let (yggdrasil_ids, live_ids) = self
                .index
                .get(|index| {
                    let yggdrasil_ids: Vec<AccountId> = index
                        .accounts
                        .iter()
                        .filter(|entry| entry.authorizer == YGGDRASIL_AUTHORIZER_ID)
                        .map(|entry| entry.account_id)
                        .collect();
                    let live_ids: HashSet<AccountId> = index
                        .accounts
                        .iter()
                        .map(|entry| entry.account_id)
                        .collect();
                    (yggdrasil_ids, live_ids)
                })
                .await;
            if self
                .sites
                .unlinked_accounts(&yggdrasil_ids)
                .await
                .is_empty()
            {
                self.sites.prune_unlinked(&live_ids).await?;
            }
        }
        Ok(())
    }

    pub async fn load(&self, reference: &AccountRef) -> Result<Box<dyn Account>> {
        let provider = self.provider(reference.account_id, &reference.authorizer)?;
        let path = self.account_path(reference).await?;
        let data = match tokio::fs::read_to_string(path).await {
            Ok(data) => data,
            Err(source) if source.kind() == ErrorKind::NotFound => {
                return Err(Error::AccountNotFound {
                    account_id: reference.account_id,
                });
            }
            Err(source) => return Err(source.into()),
        };
        let account = provider
            .decode(&data)
            .map_err(|source| Error::AccountDecode {
                account_id: reference.account_id,
                authorizer: reference.authorizer.clone(),
                source,
            })?;

        if account.account_id() != reference.account_id
            || account.authorizer_id() != reference.authorizer.as_str()
        {
            return Err(Error::AccountMismatch {
                expected_id: reference.account_id,
                expected_authorizer: reference.authorizer.clone(),
                actual_id: account.account_id(),
                actual_authorizer: account.authorizer_id().to_owned(),
            });
        }

        #[cfg(feature = "yggdrasil-auth")]
        if reference.authorizer == YGGDRASIL_AUTHORIZER_ID
            && self
                .sites
                .account_site(reference.account_id)
                .await
                .is_none()
            && let Some(site) = account_site(account.as_ref())
        {
            self.sites.link_account(reference.account_id, site).await?;
        }

        Ok(account)
    }

    /// Lists every loadable account and reports entries whose authorizer is not
    /// registered in the store's [`AccountRegistry`].
    ///
    /// Unsupported entries are kept in the index so they can be loaded again
    /// after the missing authorizer is registered.
    pub async fn try_list(&self) -> Result<AccountListing> {
        let references = self.index.get(|index| index.accounts.clone()).await;
        let mut listing = AccountListing {
            accounts: Vec::with_capacity(references.len()),
            unsupported: Vec::new(),
        };
        for reference in references {
            match self.load(&reference).await {
                Ok(account) => listing.accounts.push(account),
                Err(Error::UnknownAuthorizer { .. }) => listing.unsupported.push(reference),
                Err(source) => return Err(source),
            }
        }
        Ok(listing)
    }

    /// Lists every loadable account.
    ///
    /// Entries whose authorizer is not registered are skipped instead of
    /// failing the whole listing.
    pub async fn list(&self) -> Result<Vec<Box<dyn Account>>> {
        Ok(self.try_list().await?.accounts)
    }

    pub async fn selected(&self) -> Result<Option<Box<dyn Account>>> {
        let reference = self.index.get(|index| index.selected.clone()).await;
        match reference {
            Some(reference) => match self.load(&reference).await {
                Ok(account) => Ok(Some(account)),
                Err(Error::UnknownAuthorizer { .. }) => Ok(None),
                Err(source) => Err(source),
            },
            None => Ok(None),
        }
    }

    pub async fn refresh(&self, account_id: AccountId) -> Result<Box<dyn Account>> {
        let account = self.load_by_id(account_id).await?;
        self.persist_refresh(account).await
    }

    pub async fn select(&self, account_id: AccountId) -> Result<()> {
        let reference = self.reference(account_id).await?;

        self.index
            .set(|index| index.selected = Some(reference))
            .await?;
        Ok(())
    }

    /// Loads an account and refreshes it first when its credential is expiring.
    ///
    /// The refreshed account is persisted before it is returned.
    pub async fn account(&self, account_id: AccountId) -> Result<Box<dyn Account>> {
        let account = self.load_by_id(account_id).await?;
        if account.needs_refresh() {
            self.persist_refresh(account).await
        } else {
            Ok(account)
        }
    }

    async fn load_by_id(&self, account_id: AccountId) -> Result<Box<dyn Account>> {
        let reference = self.reference(account_id).await?;
        self.load(&reference).await
    }

    async fn persist_refresh(&self, account: Box<dyn Account>) -> Result<Box<dyn Account>> {
        let provider = self.provider(account.account_id(), account.authorizer_id())?;
        let refreshed = provider.refresh(account.as_ref()).await?;
        self.save(refreshed.as_ref()).await?;
        #[cfg(feature = "yggdrasil-auth")]
        if let Some(site) = account_site(refreshed.as_ref()) {
            self.sites.refresh(&site, &self.http_client).await?;
        }
        Ok(refreshed)
    }

    pub async fn supports_textures(&self, account_id: AccountId) -> Result<bool> {
        let reference = self.reference(account_id).await?;
        Ok(self
            .registry
            .texture_provider(&reference.authorizer)
            .is_some())
    }

    pub async fn textures(&self, account_id: AccountId) -> Result<ProfileTextures> {
        let account = self.account(account_id).await?;
        let provider = self.texture_provider(account.as_ref(), "read textures")?;
        Ok(provider.textures(account.as_ref()).await?)
    }

    pub async fn upload_skin(
        &self,
        account_id: AccountId,
        image: Vec<u8>,
        model: SkinModel,
    ) -> Result<()> {
        let account = self.account(account_id).await?;
        let provider = self.texture_provider(account.as_ref(), "upload skin")?;
        Ok(provider.upload_skin(account.as_ref(), image, model).await?)
    }

    pub async fn delete_skin(&self, account_id: AccountId) -> Result<()> {
        let account = self.account(account_id).await?;
        let provider = self.texture_provider(account.as_ref(), "delete skin")?;
        Ok(provider.delete_skin(account.as_ref()).await?)
    }

    pub async fn upload_cape(&self, account_id: AccountId, image: Vec<u8>) -> Result<()> {
        let account = self.account(account_id).await?;
        let provider = self.texture_provider(account.as_ref(), "upload cape")?;
        Ok(provider.upload_cape(account.as_ref(), image).await?)
    }

    pub async fn delete_cape(&self, account_id: AccountId) -> Result<()> {
        let account = self.account(account_id).await?;
        let provider = self.texture_provider(account.as_ref(), "delete cape")?;
        Ok(provider.delete_cape(account.as_ref()).await?)
    }

    pub async fn select_cape(&self, account_id: AccountId, cape_id: Option<String>) -> Result<()> {
        let account = self.account(account_id).await?;
        let provider = self.texture_provider(account.as_ref(), "select cape")?;
        Ok(provider.select_cape(account.as_ref(), cape_id).await?)
    }

    #[cfg(feature = "yggdrasil-auth")]
    pub async fn site_metadata(&self, site: &YggdrasilSiteId) -> Option<YggdrasilSiteMetadata> {
        self.sites.get(site).await
    }

    #[cfg(feature = "yggdrasil-auth")]
    pub async fn account_site_metadata(
        &self,
        account_id: AccountId,
    ) -> Result<Option<YggdrasilSiteMetadata>> {
        let reference = self.reference(account_id).await?;
        let site = if let Some(site) = self.sites.account_site(account_id).await {
            Some(site)
        } else if reference.authorizer == YGGDRASIL_AUTHORIZER_ID {
            let account = self.load(&reference).await?;
            account_site(account.as_ref())
        } else {
            None
        };
        let Some(site) = site else {
            return Ok(None);
        };
        self.sites
            .get_or_fetch(&site, self.site_metadata_ttl, &self.http_client)
            .await
    }

    #[cfg(feature = "yggdrasil-auth")]
    pub async fn refresh_site_metadata(
        &self,
        site: &YggdrasilSiteId,
    ) -> Result<Option<YggdrasilSiteMetadata>> {
        self.sites.refresh(site, &self.http_client).await
    }

    #[cfg(feature = "yggdrasil-auth")]
    pub async fn prune_unused_sites(&self) -> Result<()> {
        let (yggdrasil_refs, live_ids) = self
            .index
            .get(|index| {
                let yggdrasil_refs: Vec<AccountRef> = index
                    .accounts
                    .iter()
                    .filter(|entry| entry.authorizer == YGGDRASIL_AUTHORIZER_ID)
                    .cloned()
                    .collect();
                let live_ids: HashSet<AccountId> = index
                    .accounts
                    .iter()
                    .map(|entry| entry.account_id)
                    .collect();
                (yggdrasil_refs, live_ids)
            })
            .await;

        let yggdrasil_ids: Vec<AccountId> = yggdrasil_refs
            .iter()
            .map(|entry| entry.account_id)
            .collect();
        let unlinked: HashSet<AccountId> = self
            .sites
            .unlinked_accounts(&yggdrasil_ids)
            .await
            .into_iter()
            .collect();

        for reference in yggdrasil_refs
            .into_iter()
            .filter(|entry| unlinked.contains(&entry.account_id))
        {
            match self.load(&reference).await {
                Ok(_) => {}
                Err(Error::UnknownAuthorizer { .. }) => return Ok(()),
                Err(source) => return Err(source),
            }
        }

        self.sites.prune_unlinked(&live_ids).await
    }

    #[cfg(feature = "yggdrasil-auth")]
    pub async fn remove_site_metadata(&self, site: &YggdrasilSiteId) -> Result<()> {
        self.sites.remove(site).await
    }

    #[cfg(feature = "yggdrasil-auth")]
    pub async fn clear_site_metadata(&self) -> Result<()> {
        self.sites.clear().await
    }

    async fn reference(&self, account_id: AccountId) -> Result<AccountRef> {
        self.index
            .get(|index| {
                index
                    .accounts
                    .iter()
                    .find(|stored| stored.account_id == account_id)
                    .cloned()
            })
            .await
            .ok_or(Error::AccountNotFound { account_id })
    }

    async fn account_path(&self, reference: &AccountRef) -> Result<PathBuf> {
        let id = format!("accounts/{}/{}", reference.authorizer, reference.account_id);
        Ok(self
            .scope
            .get_full_path(&id, Some("json".to_owned()))
            .await?)
    }
}

#[cfg(feature = "yggdrasil-auth")]
fn account_site(account: &dyn Account) -> Option<YggdrasilSiteId> {
    account
        .credential()
        .auth_server
        .as_deref()
        .and_then(YggdrasilSiteId::new)
}
