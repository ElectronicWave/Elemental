use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub use elemental_core::auth::providers::yggdrasil::YggdrasilSiteId;
use elemental_core::{
    auth::{
        accounts::{
            AccountId,
            yggdrasil::{Meta, ServerMeta},
        },
        providers::yggdrasil::fetch_site_metadata_with_client,
    },
    http::SwappableClient,
};
use elemental_shared::{
    migrator::NoMigrator,
    persistor::{JsonFilePersistor, json_persistor},
    scope::Scope,
    store::{Store, StoreLoader},
};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, IgnoredAny, MapAccess, Visitor},
    ser::SerializeStruct,
};
use tokio::sync::watch;

use crate::error::Result;

pub const DEFAULT_YGGDRASIL_SITE_METADATA_TTL: Duration = Duration::from_secs(60 * 60 * 24);

const YGGDRASIL_SITE_INDEX_VERSION: usize = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YggdrasilSiteMetadata {
    pub meta: Meta,
    /// Unix timestamp (seconds) when this snapshot was fetched.
    pub fetched_at: u64,
}

impl Serialize for YggdrasilSiteMetadata {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("YggdrasilSiteMetadata", 4)?;
        state.serialize_field("meta", &self.meta.meta)?;
        state.serialize_field("skinDomains", &self.meta.skin_domains)?;
        state.serialize_field("signaturePublickey", &self.meta.signature_public_key)?;
        state.serialize_field("fetched_at", &self.fetched_at)?;
        state.end()
    }
}

impl<'de> Deserialize<'de> for YggdrasilSiteMetadata {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SiteMetadataVisitor;

        impl<'de> Visitor<'de> for SiteMetadataVisitor {
            type Value = YggdrasilSiteMetadata;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a Yggdrasil site metadata object")
            }

            fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut meta: Option<ServerMeta> = None;
                let mut skin_domains: Option<Vec<String>> = None;
                let mut signature_public_key: Option<String> = None;
                let mut fetched_at: Option<u64> = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "meta" => meta = Some(map.next_value()?),
                        "skinDomains" => skin_domains = Some(map.next_value()?),
                        "signaturePublickey" => signature_public_key = Some(map.next_value()?),
                        "fetched_at" => fetched_at = Some(map.next_value()?),
                        _ => {
                            let _ = map.next_value::<IgnoredAny>()?;
                        }
                    }
                }

                let fetched_at =
                    fetched_at.ok_or_else(|| de::Error::missing_field("fetched_at"))?;
                Ok(YggdrasilSiteMetadata {
                    meta: Meta {
                        meta: meta.unwrap_or_default(),
                        skin_domains: skin_domains.unwrap_or_default(),
                        signature_public_key: signature_public_key.unwrap_or_default(),
                    },
                    fetched_at,
                })
            }
        }

        deserializer.deserialize_map(SiteMetadataVisitor)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YggdrasilSiteIndex {
    #[serde(default)]
    pub accounts: BTreeMap<AccountId, YggdrasilSiteId>,
    #[serde(default)]
    pub sites: BTreeMap<YggdrasilSiteId, YggdrasilSiteMetadata>,
}

type YggdrasilSiteStoreLoader = StoreLoader<
    NoMigrator,
    Store<YggdrasilSiteIndex>,
    YggdrasilSiteIndex,
    JsonFilePersistor<Store<YggdrasilSiteIndex>>,
>;

#[derive(Clone)]
enum InFlightOutcome {
    Fetched(YggdrasilSiteMetadata),
    PersistFailed(YggdrasilSiteMetadata),
    RemoteFailed,
}

type InFlightMap = HashMap<YggdrasilSiteId, watch::Receiver<Option<InFlightOutcome>>>;

struct InFlightGuard<'a> {
    in_flight: &'a Mutex<InFlightMap>,
    site: Option<YggdrasilSiteId>,
}

impl<'a> InFlightGuard<'a> {
    fn new(in_flight: &'a Mutex<InFlightMap>, site: YggdrasilSiteId) -> Self {
        Self {
            in_flight,
            site: Some(site),
        }
    }

    fn remove(&mut self) {
        if let Some(site) = self.site.take()
            && let Ok(mut map) = self.in_flight.lock()
        {
            map.remove(&site);
        }
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.remove();
    }
}

pub(super) struct YggdrasilSiteStore {
    store: YggdrasilSiteStoreLoader,
    in_flight: Mutex<InFlightMap>,
}

impl YggdrasilSiteStore {
    pub(super) async fn open(scope: Scope) -> Result<Self> {
        let store = Store::load(
            NoMigrator,
            json_persistor("accounts/yggdrasil_sites".to_owned(), scope),
            YGGDRASIL_SITE_INDEX_VERSION,
        )
        .await?;

        Ok(Self {
            store,
            in_flight: Mutex::new(HashMap::new()),
        })
    }

    pub(super) async fn get(&self, site: &YggdrasilSiteId) -> Option<YggdrasilSiteMetadata> {
        self.store.get(|index| index.sites.get(site).cloned()).await
    }

    pub(super) async fn get_or_fetch(
        &self,
        site: &YggdrasilSiteId,
        ttl: Duration,
        http_client: &SwappableClient,
    ) -> Result<Option<YggdrasilSiteMetadata>> {
        if let Some(cached) = self.get(site).await {
            let age = now_unix_secs().saturating_sub(cached.fetched_at);
            if age < ttl.as_secs() {
                return Ok(Some(cached));
            }
        }
        self.refresh(site, http_client).await
    }

    pub(super) async fn refresh(
        &self,
        site: &YggdrasilSiteId,
        http_client: &SwappableClient,
    ) -> Result<Option<YggdrasilSiteMetadata>> {
        loop {
            let leader = {
                let mut map = self
                    .in_flight
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if let Some(rx) = map.get(site) {
                    Err(rx.clone())
                } else {
                    let (tx, rx) = watch::channel(None);
                    map.insert(site.clone(), rx);
                    Ok(tx)
                }
            };

            match leader {
                Err(mut rx) => {
                    let outcome = match rx.wait_for(|value| value.is_some()).await {
                        Ok(guard) => guard.clone(),
                        Err(_) => continue,
                    };
                    return match outcome {
                        Some(InFlightOutcome::Fetched(snapshot)) => Ok(Some(snapshot)),
                        Some(InFlightOutcome::RemoteFailed) => Ok(self.get(site).await),
                        Some(InFlightOutcome::PersistFailed(snapshot)) => {
                            self.persist(site, snapshot.clone()).await?;
                            Ok(Some(snapshot))
                        }
                        None => continue,
                    };
                }
                Ok(tx) => {
                    let mut guard = InFlightGuard::new(&self.in_flight, site.clone());
                    return match fetch_site_metadata_with_client(site.as_str(), http_client).await {
                        Ok(meta) => {
                            let snapshot = YggdrasilSiteMetadata {
                                meta,
                                fetched_at: now_unix_secs(),
                            };
                            let persist_result = self.persist(site, snapshot.clone()).await;
                            guard.remove();
                            match persist_result {
                                Ok(()) => {
                                    let _ =
                                        tx.send(Some(InFlightOutcome::Fetched(snapshot.clone())));
                                    Ok(Some(snapshot))
                                }
                                Err(err) => {
                                    let _ = tx.send(Some(InFlightOutcome::PersistFailed(snapshot)));
                                    Err(err)
                                }
                            }
                        }
                        Err(error) => {
                            tracing::warn!(
                                site = %site.as_str(),
                                %error,
                                "failed to fetch Yggdrasil site metadata"
                            );
                            guard.remove();
                            let _ = tx.send(Some(InFlightOutcome::RemoteFailed));
                            Ok(self.get(site).await)
                        }
                    };
                }
            }
        }
    }

    async fn persist(&self, site: &YggdrasilSiteId, snapshot: YggdrasilSiteMetadata) -> Result<()> {
        self.store
            .set(|index| {
                index.sites.insert(site.clone(), snapshot);
            })
            .await?;
        Ok(())
    }

    pub(super) async fn account_site(&self, account_id: AccountId) -> Option<YggdrasilSiteId> {
        self.store
            .get(|index| index.accounts.get(&account_id).cloned())
            .await
    }

    pub(super) async fn link_account(
        &self,
        account_id: AccountId,
        site: YggdrasilSiteId,
    ) -> Result<()> {
        let already_linked = self
            .store
            .get(|index| index.accounts.get(&account_id) == Some(&site))
            .await;
        if already_linked {
            return Ok(());
        }
        self.store
            .set(|index| {
                index.accounts.insert(account_id, site);
            })
            .await?;
        Ok(())
    }

    pub(super) async fn unlink_account(&self, account_id: AccountId) -> Result<()> {
        let exists = self
            .store
            .get(|index| index.accounts.contains_key(&account_id))
            .await;
        if !exists {
            return Ok(());
        }
        self.store
            .set(|index| {
                index.accounts.remove(&account_id);
            })
            .await?;
        Ok(())
    }

    pub(super) async fn unlinked_accounts(
        &self,
        yggdrasil_account_ids: &[AccountId],
    ) -> Vec<AccountId> {
        self.store
            .get(|index| {
                yggdrasil_account_ids
                    .iter()
                    .copied()
                    .filter(|id| !index.accounts.contains_key(id))
                    .collect()
            })
            .await
    }

    pub(super) async fn prune_unlinked(&self, live_accounts: &HashSet<AccountId>) -> Result<()> {
        let needs_prune = self
            .store
            .get(|index| {
                let stale_links = index
                    .accounts
                    .keys()
                    .any(|account_id| !live_accounts.contains(account_id));
                let active_sites: HashSet<&YggdrasilSiteId> = index
                    .accounts
                    .iter()
                    .filter(|(account_id, _)| live_accounts.contains(account_id))
                    .map(|(_, site)| site)
                    .collect();
                let stale_sites = index.sites.keys().any(|site| !active_sites.contains(site));
                stale_links || stale_sites
            })
            .await;
        if !needs_prune {
            return Ok(());
        }
        self.store
            .set(|index| {
                index
                    .accounts
                    .retain(|account_id, _| live_accounts.contains(account_id));
                let active_sites: HashSet<YggdrasilSiteId> =
                    index.accounts.values().cloned().collect();
                index.sites.retain(|site, _| active_sites.contains(site));
            })
            .await?;
        Ok(())
    }

    pub(super) async fn remove(&self, site: &YggdrasilSiteId) -> Result<()> {
        let exists = self.store.get(|index| index.sites.contains_key(site)).await;
        if !exists {
            return Ok(());
        }
        self.store
            .set(|index| {
                index.sites.remove(site);
            })
            .await?;
        Ok(())
    }

    pub(super) async fn clear(&self) -> Result<()> {
        let is_empty = self.store.get(|index| index.sites.is_empty()).await;
        if is_empty {
            return Ok(());
        }
        self.store
            .set(|index| {
                index.sites.clear();
            })
            .await?;
        Ok(())
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
