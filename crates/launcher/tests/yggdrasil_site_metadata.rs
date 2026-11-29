#![cfg(feature = "yggdrasil-auth")]

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use elemental_core::{
    auth::{
        accounts::Account,
        authorizers::{offline::OfflineAuthorizer, yggdrasil::YggdrasilAuthorizer},
    },
    http::{HttpClientConfig, SwappableClient},
};
use elemental_launcher::{AccountStore, YggdrasilSiteId};
use elemental_shared::scope::Scope;
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, Notify},
    task::JoinHandle,
};

mod common;

struct MockServerState {
    server_name: Mutex<String>,
    metadata_hits: AtomicUsize,
    fail_metadata: AtomicBool,
    hold_metadata: Option<Arc<Notify>>,
    entered_metadata: Option<Arc<Notify>>,
    requests: Mutex<Vec<(String, String, Option<String>)>>,
}

struct MockYggdrasilServer {
    base_url: String,
    state: Arc<MockServerState>,
    handle: JoinHandle<()>,
}

impl MockYggdrasilServer {
    async fn start(server_name: &str) -> Self {
        Self::start_with_hooks(server_name, None, None).await
    }

    async fn start_with_hooks(
        server_name: &str,
        entered_metadata: Option<Arc<Notify>>,
        hold_metadata: Option<Arc<Notify>>,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(MockServerState {
            server_name: Mutex::new(server_name.to_owned()),
            metadata_hits: AtomicUsize::new(0),
            fail_metadata: AtomicBool::new(false),
            hold_metadata,
            entered_metadata,
            requests: Mutex::new(Vec::new()),
        });
        let server_state = Arc::clone(&state);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let state = Arc::clone(&server_state);
                tokio::spawn(async move {
                    handle_connection(stream, state).await;
                });
            }
        });
        Self {
            base_url: format!("http://{addr}"),
            state,
            handle,
        }
    }

    fn metadata_hits(&self) -> usize {
        self.state.metadata_hits.load(Ordering::SeqCst)
    }

    fn set_fail_metadata(&self, fail: bool) {
        self.state.fail_metadata.store(fail, Ordering::SeqCst);
    }

    async fn set_server_name(&self, name: &str) {
        *self.state.server_name.lock().await = name.to_owned();
    }

    async fn take_requests(&self) -> Vec<(String, String, Option<String>)> {
        std::mem::take(&mut *self.state.requests.lock().await)
    }
}

impl Drop for MockYggdrasilServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn read_http_request(
    stream: &mut TcpStream,
) -> Option<(String, String, Option<String>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    let header_end = loop {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };

    let headers_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = headers_str.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();

    let mut content_length = 0usize;
    let mut user_agent = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse::<usize>().ok().unwrap_or(0);
            } else if name.eq_ignore_ascii_case("user-agent") {
                user_agent = Some(value.trim().to_owned());
            }
        }
    }

    while buf.len() < header_end + content_length {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[header_end..buf.len().min(header_end + content_length)].to_vec();
    Some((method, path, user_agent, body))
}

async fn write_json_response(stream: &mut TcpStream, status: &str, body: &serde_json::Value) {
    let payload = serde_json::to_vec(body).unwrap();
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    let _ = stream.write_all(&payload).await;
    let _ = stream.flush().await;
}

async fn handle_connection(mut stream: TcpStream, state: Arc<MockServerState>) {
    let Some((method, path, user_agent, body)) = read_http_request(&mut stream).await else {
        return;
    };
    state
        .requests
        .lock()
        .await
        .push((method.clone(), path.clone(), user_agent));

    match (method.as_str(), path.as_str()) {
        ("GET", "/") => {
            state.metadata_hits.fetch_add(1, Ordering::SeqCst);
            if let Some(entered) = &state.entered_metadata {
                entered.notify_waiters();
            }
            if let Some(hold) = &state.hold_metadata {
                hold.notified().await;
            }
            if state.fail_metadata.load(Ordering::SeqCst) {
                write_json_response(&mut stream, "500 Internal Server Error", &json!({})).await;
                return;
            }
            let server_name = state.server_name.lock().await.clone();
            write_json_response(
                &mut stream,
                "200 OK",
                &json!({
                    "meta": {
                        "serverName": server_name,
                        "implementationName": "mock-yggdrasil",
                        "implementationVersion": "1.0.0",
                        "links": {
                            "homepage": "https://example.com",
                            "register": "https://example.com/register"
                        },
                        "feature.non_email_login": true
                    },
                    "skinDomains": ["textures.example.com"],
                    "signaturePublickey": "-----BEGIN PUBLIC KEY-----\nMOCK\n-----END PUBLIC KEY-----"
                }),
            )
            .await;
        }
        ("POST", "/authserver/authenticate") => {
            let req: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let username = req["username"].as_str().unwrap_or("Player");
            let profile_id = format!("{username}-uuid");
            write_json_response(
                &mut stream,
                "200 OK",
                &json!({
                    "accessToken": format!("access-{username}"),
                    "clientToken": req["clientToken"].as_str().unwrap_or("client-token"),
                    "selectedProfile": {
                        "id": profile_id,
                        "name": username
                    }
                }),
            )
            .await;
        }
        ("POST", "/authserver/refresh") => {
            let req: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let name = req["selectedProfile"]["name"].as_str().unwrap_or("Player");
            let id = req["selectedProfile"]["id"]
                .as_str()
                .unwrap_or("player-uuid");
            write_json_response(
                &mut stream,
                "200 OK",
                &json!({
                    "accessToken": "refreshed-access",
                    "clientToken": req["clientToken"].as_str().unwrap_or("client-token"),
                    "selectedProfile": {
                        "id": id,
                        "name": name
                    }
                }),
            )
            .await;
        }
        _ => {
            write_json_response(&mut stream, "404 Not Found", &json!({})).await;
        }
    }
}

#[test]
fn yggdrasil_site_id_normalizes_urls() {
    assert_eq!(
        YggdrasilSiteId::new("  HTTPS://LittleSkin.CN:443/api/yggdrasil///?x=1#frag  ")
            .unwrap()
            .as_str(),
        "https://littleskin.cn/api/yggdrasil"
    );
    assert_eq!(
        YggdrasilSiteId::new("littleskin.cn/api/yggdrasil/")
            .unwrap()
            .as_str(),
        "https://littleskin.cn/api/yggdrasil"
    );
    assert_eq!(
        YggdrasilSiteId::new("HTTP://127.0.0.1:80/")
            .unwrap()
            .as_str(),
        "http://127.0.0.1"
    );
    assert_eq!(
        YggdrasilSiteId::new("http://127.0.0.1:8080/")
            .unwrap()
            .as_str(),
        "http://127.0.0.1:8080"
    );
    assert!(YggdrasilSiteId::new("   ").is_none());
    assert!(YggdrasilSiteId::new("ftp://example.com").is_none());
    assert!(YggdrasilSiteId::new("mailto:user@example.com").is_none());
}

#[tokio::test]
async fn sign_in_persists_shared_site_metadata_and_reads_offline() {
    let server = MockYggdrasilServer::start("LittleSkin").await;
    let root = common::temp_root("elemental-yggdrasil-site-persist");
    let scope = Scope::Directory(root.clone());
    let store = AccountStore::open(scope.clone()).await.unwrap();

    let site_id = YggdrasilSiteId::new(&format!("  {}/  ", server.base_url)).unwrap();
    assert_eq!(site_id.as_str(), server.base_url);

    let first = store
        .sign_in(&YggdrasilAuthorizer::new(
            format!("{}/", server.base_url),
            "Alice",
            "pw",
        ))
        .await
        .unwrap();
    let noisy_url = server.base_url.replacen("http://", "HTTP://", 1) + "///?ignored=1#frag";
    let first_same_user = store
        .sign_in(&YggdrasilAuthorizer::new(noisy_url.clone(), "Alice", "pw"))
        .await
        .unwrap();
    assert_eq!(first_same_user.account_id(), first.account_id());
    let second = store
        .sign_in(&YggdrasilAuthorizer::new(noisy_url, "Bob", "pw"))
        .await
        .unwrap();

    let index = store.index().await;
    assert_eq!(index.accounts.len(), 2);

    let sites_file = root
        .join(".elemental")
        .join("accounts")
        .join("yggdrasil_sites.json");
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&sites_file).unwrap()).unwrap();
    let accounts_obj = raw["value"]["accounts"].as_object().unwrap();
    assert_eq!(accounts_obj.len(), 2);
    assert_eq!(
        accounts_obj[&first.account_id().to_string()].as_str(),
        Some(site_id.as_str())
    );
    assert_eq!(
        accounts_obj[&second.account_id().to_string()].as_str(),
        Some(site_id.as_str())
    );
    let sites_obj = raw["value"]["sites"].as_object().unwrap();
    assert_eq!(sites_obj.len(), 1);
    assert!(sites_obj.contains_key(site_id.as_str()));

    drop(server);

    let reopened = AccountStore::open(scope).await.unwrap();
    let cached = reopened.site_metadata(&site_id).await.unwrap();
    assert_eq!(cached.meta.meta.server_name.as_deref(), Some("LittleSkin"));
    assert_eq!(
        cached.meta.skin_domains,
        vec!["textures.example.com".to_owned()]
    );

    let alice_meta = reopened
        .account_site_metadata(first.account_id())
        .await
        .unwrap()
        .unwrap();
    let bob_meta = reopened
        .account_site_metadata(second.account_id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(alice_meta, bob_meta);

    common::remove(&root);
}

#[tokio::test]
async fn concurrent_refresh_site_metadata_deduplicates_http_requests() {
    let entered = Arc::new(Notify::new());
    let hold = Arc::new(Notify::new());
    let server = MockYggdrasilServer::start_with_hooks(
        "SingleFlight",
        Some(entered.clone()),
        Some(hold.clone()),
    )
    .await;

    let root = common::temp_root("elemental-yggdrasil-single-flight");
    let store = Arc::new(
        AccountStore::open(Scope::Directory(root.clone()))
            .await
            .unwrap(),
    );
    let site_id = YggdrasilSiteId::new(&server.base_url).unwrap();

    let store_a = Arc::clone(&store);
    let site_a = site_id.clone();
    let task_a = tokio::spawn(async move { store_a.refresh_site_metadata(&site_a).await });

    entered.notified().await;

    let store_b = Arc::clone(&store);
    let site_b = site_id.clone();
    let task_b = tokio::spawn(async move { store_b.refresh_site_metadata(&site_b).await });

    tokio::task::yield_now().await;
    hold.notify_waiters();

    let res_a = task_a.await.unwrap().unwrap().unwrap();
    let res_b = task_b.await.unwrap().unwrap().unwrap();
    assert_eq!(res_a.meta.meta.server_name.as_deref(), Some("SingleFlight"));
    assert_eq!(res_a, res_b);
    assert_eq!(server.metadata_hits(), 1);

    common::remove(&root);
}

#[tokio::test]
async fn network_failure_preserves_cached_metadata_and_does_not_fail_refresh() {
    let server = MockYggdrasilServer::start("CachedServer").await;
    let root = common::temp_root("elemental-yggdrasil-fallback");
    let store = AccountStore::open(Scope::Directory(root.clone()))
        .await
        .unwrap();
    let site_id = YggdrasilSiteId::new(&server.base_url).unwrap();

    let account = store
        .sign_in(&YggdrasilAuthorizer::new(
            server.base_url.clone(),
            "Alice",
            "pw",
        ))
        .await
        .unwrap();

    server.set_fail_metadata(true);

    let refreshed_meta = store
        .refresh_site_metadata(&site_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        refreshed_meta.meta.meta.server_name.as_deref(),
        Some("CachedServer")
    );

    store.refresh(account.account_id()).await.unwrap();
    let still_cached = store.site_metadata(&site_id).await.unwrap();
    assert_eq!(
        still_cached.meta.meta.server_name.as_deref(),
        Some("CachedServer")
    );

    let missing_site = YggdrasilSiteId::new("http://127.0.0.1:9").unwrap();
    assert!(
        store
            .refresh_site_metadata(&missing_site)
            .await
            .unwrap()
            .is_none()
    );

    common::remove(&root);
}

#[tokio::test]
async fn account_site_metadata_respects_ttl_and_avoids_unnecessary_fetches() {
    let server = MockYggdrasilServer::start("InitialName").await;
    let root = common::temp_root("elemental-yggdrasil-ttl");
    let scope = Scope::Directory(root.clone());

    let store = AccountStore::open(scope.clone()).await.unwrap();
    let account = store
        .sign_in(&YggdrasilAuthorizer::new(
            server.base_url.clone(),
            "Alice",
            "pw",
        ))
        .await
        .unwrap();
    assert_eq!(server.metadata_hits(), 1);

    server.set_server_name("UpdatedName").await;

    let cached = store
        .account_site_metadata(account.account_id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cached.meta.meta.server_name.as_deref(), Some("InitialName"));
    assert_eq!(server.metadata_hits(), 1);

    let zero_ttl_store = AccountStore::open(scope)
        .await
        .unwrap()
        .with_site_metadata_ttl(Duration::ZERO);
    let refreshed = zero_ttl_store
        .account_site_metadata(account.account_id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        refreshed.meta.meta.server_name.as_deref(),
        Some("UpdatedName")
    );
    assert_eq!(server.metadata_hits(), 2);

    common::remove(&root);
}

#[tokio::test]
async fn legacy_account_without_site_in_index_is_backfilled() {
    let server = MockYggdrasilServer::start("LegacySite").await;
    let root = common::temp_root("elemental-yggdrasil-backfill");
    let scope = Scope::Directory(root.clone());

    let store = AccountStore::open(scope.clone()).await.unwrap();
    let account = store
        .sign_in(&YggdrasilAuthorizer::new(
            server.base_url.clone(),
            "LegacyUser",
            "pw",
        ))
        .await
        .unwrap();
    let site_id = YggdrasilSiteId::new(&server.base_url).unwrap();

    store.remove_site_metadata(&site_id).await.unwrap();
    assert!(store.site_metadata(&site_id).await.is_none());

    let sites_path = root
        .join(".elemental")
        .join("accounts")
        .join("yggdrasil_sites.json");
    let mut raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&sites_path).unwrap()).unwrap();
    raw["value"]["accounts"].as_object_mut().unwrap().clear();
    std::fs::write(&sites_path, serde_json::to_string(&raw).unwrap()).unwrap();

    let reopened = AccountStore::open(scope).await.unwrap();

    let meta = reopened
        .account_site_metadata(account.account_id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(meta.meta.meta.server_name.as_deref(), Some("LegacySite"));
    let backfilled: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&sites_path).unwrap()).unwrap();
    assert_eq!(
        backfilled["value"]["accounts"][&account.account_id().to_string()].as_str(),
        Some(site_id.as_str())
    );

    let offline = reopened
        .sign_in(&OfflineAuthorizer {
            username: "OfflineUser".to_owned(),
        })
        .await
        .unwrap();
    assert!(
        reopened
            .account_site_metadata(offline.account_id())
            .await
            .unwrap()
            .is_none()
    );

    common::remove(&root);
}

#[tokio::test]
async fn remove_and_cleanup_methods_prune_unused_sites() {
    let server_a = MockYggdrasilServer::start("SiteA").await;
    let server_b = MockYggdrasilServer::start("SiteB").await;
    let root = common::temp_root("elemental-yggdrasil-gc");
    let scope = Scope::Directory(root.clone());
    let store = AccountStore::open(scope).await.unwrap();

    let site_a = YggdrasilSiteId::new(&server_a.base_url).unwrap();
    let site_b = YggdrasilSiteId::new(&server_b.base_url).unwrap();

    let a1 = store
        .sign_in(&YggdrasilAuthorizer::new(
            server_a.base_url.clone(),
            "A1",
            "pw",
        ))
        .await
        .unwrap();
    let a2 = store
        .sign_in(&YggdrasilAuthorizer::new(
            server_a.base_url.clone(),
            "A2",
            "pw",
        ))
        .await
        .unwrap();
    let _b1 = store
        .sign_in(&YggdrasilAuthorizer::new(
            server_b.base_url.clone(),
            "B1",
            "pw",
        ))
        .await
        .unwrap();

    store.remove(a1.account_id()).await.unwrap();
    assert!(store.site_metadata(&site_a).await.is_some());

    store.remove(a2.account_id()).await.unwrap();
    assert!(store.site_metadata(&site_a).await.is_none());
    assert!(store.site_metadata(&site_b).await.is_some());

    let orphan_site = YggdrasilSiteId::new("https://orphan.example.com").unwrap();
    let sites_path = root
        .join(".elemental")
        .join("accounts")
        .join("yggdrasil_sites.json");
    let mut raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&sites_path).unwrap()).unwrap();
    raw["value"]["sites"][orphan_site.as_str()] = json!({
        "meta": { "serverName": "Orphan" },
        "skinDomains": [],
        "signaturePublickey": "",
        "fetched_at": 1
    });
    std::fs::write(&sites_path, serde_json::to_string(&raw).unwrap()).unwrap();

    let reopened = AccountStore::open(Scope::Directory(root.clone()))
        .await
        .unwrap();
    assert!(reopened.site_metadata(&orphan_site).await.is_some());
    reopened.prune_unused_sites().await.unwrap();
    assert!(reopened.site_metadata(&orphan_site).await.is_none());
    assert!(reopened.site_metadata(&site_b).await.is_some());

    reopened.clear_site_metadata().await.unwrap();
    assert!(reopened.site_metadata(&site_b).await.is_none());

    common::remove(&root);
}

#[tokio::test]
async fn swappable_client_updates_yggdrasil_requests_after_swap() {
    let server = MockYggdrasilServer::start("SwappableSite").await;
    let root = common::temp_root("elemental-yggdrasil-swappable-client");
    let client =
        SwappableClient::new(HttpClientConfig::new().user_agent("elemental-test/v1")).unwrap();
    let store = AccountStore::open_with_http_client(Scope::Directory(root.clone()), client.clone())
        .await
        .unwrap();
    let site_id = YggdrasilSiteId::new(&server.base_url).unwrap();

    let authorizer = YggdrasilAuthorizer::new(server.base_url.clone(), "Alice", "pw")
        .with_http_client(client.clone());
    let account = store.sign_in(&authorizer).await.unwrap();
    assert!(store.supports_textures(account.account_id()).await.unwrap());
    store.refresh(account.account_id()).await.unwrap();

    let v1_requests = server.take_requests().await;
    assert_eq!(v1_requests.len(), 4);
    assert!(
        v1_requests
            .iter()
            .any(|(m, p, _)| m == "POST" && p == "/authserver/authenticate")
    );
    assert!(
        v1_requests
            .iter()
            .any(|(m, p, _)| m == "POST" && p == "/authserver/refresh")
    );
    assert!(v1_requests.iter().any(|(m, p, _)| m == "GET" && p == "/"));
    assert!(
        v1_requests
            .iter()
            .all(|(_, _, ua)| ua.as_deref() == Some("elemental-test/v1"))
    );

    client
        .update(|cfg| cfg.user_agent("elemental-test/v2"))
        .unwrap();
    store.refresh_site_metadata(&site_id).await.unwrap();
    store.refresh(account.account_id()).await.unwrap();

    let v2_requests = server.take_requests().await;
    assert_eq!(v2_requests.len(), 3);
    assert!(
        v2_requests
            .iter()
            .all(|(_, _, ua)| ua.as_deref() == Some("elemental-test/v2"))
    );

    common::remove(&root);
}
