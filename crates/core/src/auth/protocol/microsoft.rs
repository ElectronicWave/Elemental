use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::multipart::{Form, Part};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};

use crate::auth::error::{
    Error, MicrosoftOAuthError, MinecraftExchangeError, Result, XuidDecodeError,
};
use crate::auth::texture::{Cape, ProfileTextures, Skin, SkinModel, TextureType};
use crate::http::{HttpClientError, SwappableClient};

const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MSA_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const XBOX_USER_AUTHENTICATE_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XBOX_XSTS_AUTHORIZE_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MINECRAFT_LOGIN_WITH_XBOX_URL: &str =
    "https://api.minecraftservices.com/authentication/login_with_xbox";
const MINECRAFT_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MINECRAFT_SKIN_UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const MINECRAFT_ACTIVE_SKIN_URL: &str =
    "https://api.minecraftservices.com/minecraft/profile/skins/active";
const MINECRAFT_ACTIVE_CAPE_URL: &str =
    "https://api.minecraftservices.com/minecraft/profile/capes/active";

const DEVICE_CODE_SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_CODE_GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const DEFAULT_DEVICE_POLL_INTERVAL_SECS: u64 = 5;
const SLOW_DOWN_INTERVAL_INCREMENT_SECS: u64 = 5;
const XERR_NO_XBOX: u32 = 2_148_916_233;
const XERR_ADD_TO_FAMILY: u32 = 2_148_916_238;

pub(crate) struct DeviceAuthorization {
    pub(crate) device_code: String,
    pub(crate) user_code: String,
    pub(crate) verification_uri: String,
    pub(crate) expires_in: u64,
    pub(crate) interval: u64,
}

pub(crate) struct ExchangedMinecraftSession {
    pub(crate) username: String,
    pub(crate) uuid: String,
    pub(crate) access_token: String,
    pub(crate) refresh_token: String,
    pub(crate) xuid: Option<String>,
    pub(crate) expires_at: u64,
}

#[derive(Clone)]
pub(crate) struct MicrosoftAuthClient {
    http_client: SwappableClient,
}

impl MicrosoftAuthClient {
    pub(crate) fn new(http_client: SwappableClient) -> Self {
        Self { http_client }
    }

    pub(crate) fn try_default() -> Result<Self> {
        SwappableClient::try_default()
            .map(Self::new)
            .map_err(|HttpClientError::Build { source }| Error::HttpClientBuild { source })
    }

    pub(crate) async fn request_device_code(&self, client_id: &str) -> Result<DeviceAuthorization> {
        let client = self.http_client.no_redirect_client();
        let response: DeviceCodeResponse = post_oauth_form(
            &client,
            DEVICE_CODE_URL,
            &[("client_id", client_id), ("scope", DEVICE_CODE_SCOPE)],
        )
        .await
        .map_err(|source| Error::DeviceCodeRequest { source })?;

        Ok(DeviceAuthorization {
            device_code: response.device_code,
            user_code: response.user_code,
            verification_uri: response.verification_uri,
            expires_in: response.expires_in,
            interval: response
                .interval
                .unwrap_or(DEFAULT_DEVICE_POLL_INTERVAL_SECS)
                .max(1),
        })
    }

    pub(crate) async fn exchange_device_code(
        &self,
        client_id: &str,
        device: &DeviceAuthorization,
    ) -> Result<ExchangedMinecraftSession> {
        let oauth_client = self.http_client.no_redirect_client();
        let token = poll_device_token(&oauth_client, client_id, device)
            .await
            .map_err(|source| Error::DeviceTokenRequest { source })?;
        let refresh_token = token
            .refresh_token
            .filter(|value| !value.is_empty())
            .ok_or(Error::MicrosoftRefreshTokenMissing)?;

        self.exchange_microsoft_token(&token.access_token, refresh_token, None)
            .await
    }

    pub(crate) async fn refresh_session(
        &self,
        client_id: &str,
        existing_refresh_token: &str,
        existing_xuid: Option<String>,
    ) -> Result<ExchangedMinecraftSession> {
        let oauth_client = self.http_client.no_redirect_client();
        let token: OAuthTokenResponse = post_oauth_form(
            &oauth_client,
            MSA_TOKEN_URL,
            &[
                ("grant_type", "refresh_token"),
                ("client_id", client_id),
                ("refresh_token", existing_refresh_token),
            ],
        )
        .await
        .map_err(|source| Error::RefreshTokenRequest { source })?;
        let refresh_token = token
            .refresh_token
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| existing_refresh_token.to_owned());

        self.exchange_microsoft_token(&token.access_token, refresh_token, existing_xuid)
            .await
    }

    pub(crate) async fn textures(&self, access_token: &str) -> Result<ProfileTextures> {
        let client = self.http_client.client();
        let profile = fetch_minecraft_profile(&client, access_token).await?;
        profile_textures(profile)
    }

    pub(crate) async fn upload_skin(
        &self,
        access_token: &str,
        image: Vec<u8>,
        model: SkinModel,
    ) -> Result<()> {
        let variant = match model {
            SkinModel::Classic => "classic",
            SkinModel::Slim => "slim",
        };
        let file = Part::bytes(image)
            .file_name("skin.png")
            .mime_str("image/png")
            .map_err(|source| Error::TextureRequest {
                operation: "upload skin",
                source,
            })?;
        let form = Form::new().text("variant", variant).part("file", file);
        send_texture_request(
            self.http_client
                .client()
                .post(MINECRAFT_SKIN_UPLOAD_URL)
                .bearer_auth(access_token)
                .multipart(form),
            "upload skin",
        )
        .await
    }

    pub(crate) async fn delete_skin(&self, access_token: &str) -> Result<()> {
        send_texture_request(
            self.http_client
                .client()
                .delete(MINECRAFT_ACTIVE_SKIN_URL)
                .bearer_auth(access_token),
            "delete skin",
        )
        .await
    }

    pub(crate) async fn select_cape(
        &self,
        access_token: &str,
        cape_id: Option<String>,
    ) -> Result<()> {
        let client = self.http_client.client();
        let request = match cape_id {
            Some(cape_id) => {
                #[derive(Serialize)]
                struct CapeRequest {
                    #[serde(rename = "capeId")]
                    cape_id: String,
                }
                let body = serde_json::to_vec(&CapeRequest { cape_id })
                    .expect("serializing CapeRequest cannot fail");
                client
                    .put(MINECRAFT_ACTIVE_CAPE_URL)
                    .header(CONTENT_TYPE, "application/json")
                    .body(body)
            }
            None => client.delete(MINECRAFT_ACTIVE_CAPE_URL),
        };
        send_texture_request(request.bearer_auth(access_token), "select cape").await
    }

    async fn exchange_microsoft_token(
        &self,
        microsoft_access_token: &str,
        refresh_token: String,
        existing_xuid: Option<String>,
    ) -> Result<ExchangedMinecraftSession> {
        let client = self.http_client.client();
        let mc_token = exchange_for_minecraft_token(&client, microsoft_access_token)
            .await
            .map_err(|source| Error::MinecraftExchange { source })?;
        let profile = fetch_minecraft_profile(&client, &mc_token.access_token).await?;
        let xuid = existing_xuid.filter(|xuid| !xuid.is_empty()).or_else(|| {
            match xuid_from_access_token(&mc_token.access_token) {
                Ok(xuid) => Some(xuid),
                Err(error) => {
                    tracing::warn!(%error, "failed to extract XUID from Minecraft access token");
                    None
                }
            }
        });

        Ok(ExchangedMinecraftSession {
            username: profile.name,
            uuid: profile.id,
            access_token: mc_token.access_token,
            refresh_token,
            xuid,
            expires_at: unix_now().saturating_add(u64::from(mc_token.expires_in)),
        })
    }
}

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[derive(Debug, Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OAuthTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OAuthErrorBody {
    error: String,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XboxAuthResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: Option<XboxDisplayClaims>,
}

#[derive(Debug, Deserialize)]
struct XboxDisplayClaims {
    #[serde(default)]
    xui: Vec<XboxXuiClaim>,
}

#[derive(Debug, Deserialize)]
struct XboxXuiClaim {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct XboxErrorResponse {
    #[serde(rename = "XErr")]
    code: u32,
}

#[derive(Debug, Deserialize)]
struct MinecraftAuthResponse {
    access_token: String,
    expires_in: u32,
}

#[derive(Debug, Deserialize)]
struct MinecraftProfileResponse {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<MinecraftTexture>,
    #[serde(default)]
    capes: Vec<MinecraftTexture>,
}

#[derive(Debug, Deserialize)]
struct MinecraftTexture {
    id: Option<String>,
    state: String,
    url: String,
    variant: Option<String>,
    alias: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MinecraftAccessTokenClaims {
    xuid: String,
}

async fn post_oauth_form<T: for<'de> Deserialize<'de>>(
    client: &Client,
    url: &str,
    fields: &[(&str, &str)],
) -> std::result::Result<T, MicrosoftOAuthError> {
    let body = encode_form_body(fields);
    let response = client
        .post(url)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(ACCEPT, "application/json")
        .body(body)
        .send()
        .await?;
    let status = response.status();
    let bytes = response.bytes().await?;
    if status.is_success() {
        return serde_json::from_slice(&bytes).map_err(MicrosoftOAuthError::Decode);
    }
    Err(parse_oauth_error(status, &bytes))
}

async fn poll_device_token(
    client: &Client,
    client_id: &str,
    device: &DeviceAuthorization,
) -> std::result::Result<OAuthTokenResponse, MicrosoftOAuthError> {
    let deadline = Instant::now() + Duration::from_secs(device.expires_in);
    let mut interval = Duration::from_secs(device.interval.max(1));
    let form_body = encode_form_body(&[
        ("grant_type", DEVICE_CODE_GRANT_TYPE),
        ("client_id", client_id),
        ("device_code", &device.device_code),
    ]);

    loop {
        if Instant::now() >= deadline {
            return Err(MicrosoftOAuthError::ExpiredToken);
        }

        let response = client
            .post(MSA_TOKEN_URL)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ACCEPT, "application/json")
            .body(form_body.clone())
            .send()
            .await?;
        let status = response.status();
        let bytes = response.bytes().await?;

        if status.is_success() {
            return serde_json::from_slice(&bytes).map_err(MicrosoftOAuthError::Decode);
        }

        if let Ok(oauth_err) = serde_json::from_slice::<OAuthErrorBody>(&bytes) {
            match oauth_err.error.as_str() {
                "authorization_pending" => {
                    sleep_until_or_expire(interval, deadline).await?;
                    continue;
                }
                "slow_down" => {
                    interval += Duration::from_secs(SLOW_DOWN_INTERVAL_INCREMENT_SECS);
                    sleep_until_or_expire(interval, deadline).await?;
                    continue;
                }
                "expired_token" => return Err(MicrosoftOAuthError::ExpiredToken),
                "access_denied" => return Err(MicrosoftOAuthError::AccessDenied),
                _ => {
                    return Err(MicrosoftOAuthError::Provider {
                        error: oauth_err.error,
                        description: oauth_err.error_description,
                    });
                }
            }
        }

        return Err(MicrosoftOAuthError::HttpStatus {
            status,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        });
    }
}

async fn sleep_until_or_expire(
    interval: Duration,
    deadline: Instant,
) -> std::result::Result<(), MicrosoftOAuthError> {
    let now = Instant::now();
    if now >= deadline {
        return Err(MicrosoftOAuthError::ExpiredToken);
    }
    let remaining = deadline.saturating_duration_since(now);
    if interval >= remaining {
        tokio::time::sleep(remaining).await;
        return Err(MicrosoftOAuthError::ExpiredToken);
    }
    tokio::time::sleep(interval).await;
    Ok(())
}

fn parse_oauth_error(status: StatusCode, bytes: &[u8]) -> MicrosoftOAuthError {
    if let Ok(oauth_err) = serde_json::from_slice::<OAuthErrorBody>(bytes) {
        return match oauth_err.error.as_str() {
            "expired_token" => MicrosoftOAuthError::ExpiredToken,
            "access_denied" => MicrosoftOAuthError::AccessDenied,
            _ => MicrosoftOAuthError::Provider {
                error: oauth_err.error,
                description: oauth_err.error_description,
            },
        };
    }

    MicrosoftOAuthError::HttpStatus {
        status,
        body: String::from_utf8_lossy(bytes).into_owned(),
    }
}

async fn exchange_for_minecraft_token(
    client: &Client,
    microsoft_access_token: &str,
) -> std::result::Result<MinecraftAuthResponse, MinecraftExchangeError> {
    let (xbox_token, user_hash) = authenticate_xbox_live(client, microsoft_access_token).await?;
    let xsts_token = authorize_xsts(client, xbox_token).await?;

    #[derive(Serialize)]
    struct MinecraftLoginRequest {
        #[serde(rename = "identityToken")]
        identity_token: String,
    }

    let (status, bytes) = post_json(
        client,
        MINECRAFT_LOGIN_WITH_XBOX_URL,
        &MinecraftLoginRequest {
            identity_token: format!("XBL3.0 x={user_hash};{xsts_token}"),
        },
    )
    .await?;
    if !status.is_success() {
        return Err(MinecraftExchangeError::HttpStatus {
            status,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        });
    }

    let response: MinecraftAuthResponse = serde_json::from_slice(&bytes)?;
    if response.access_token.is_empty() {
        return Err(MinecraftExchangeError::EmptyAccessToken);
    }
    Ok(response)
}

async fn authenticate_xbox_live(
    client: &Client,
    microsoft_access_token: &str,
) -> std::result::Result<(String, String), MinecraftExchangeError> {
    #[derive(Serialize)]
    struct Properties {
        #[serde(rename = "AuthMethod")]
        auth_method: &'static str,
        #[serde(rename = "SiteName")]
        site_name: &'static str,
        #[serde(rename = "RpsTicket")]
        rps_ticket: String,
    }

    #[derive(Serialize)]
    struct XboxTokenRequest {
        #[serde(rename = "Properties")]
        properties: Properties,
        #[serde(rename = "RelyingParty")]
        relying_party: &'static str,
        #[serde(rename = "TokenType")]
        token_type: &'static str,
    }

    let (status, bytes) = post_json(
        client,
        XBOX_USER_AUTHENTICATE_URL,
        &XboxTokenRequest {
            properties: Properties {
                auth_method: "RPS",
                site_name: "user.auth.xboxlive.com",
                rps_ticket: format!("d={microsoft_access_token}"),
            },
            relying_party: "http://auth.xboxlive.com",
            token_type: "JWT",
        },
    )
    .await?;
    if !status.is_success() {
        return Err(MinecraftExchangeError::HttpStatus {
            status,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        });
    }

    let response: XboxAuthResponse = serde_json::from_slice(&bytes)?;
    let user_hash = response
        .display_claims
        .and_then(|claims| claims.xui.into_iter().next())
        .map(|claim| claim.uhs)
        .ok_or(MinecraftExchangeError::MissingClaims)?;
    Ok((response.token, user_hash))
}

async fn authorize_xsts(
    client: &Client,
    xbox_token: String,
) -> std::result::Result<String, MinecraftExchangeError> {
    #[derive(Serialize)]
    struct Properties {
        #[serde(rename = "SandboxId")]
        sandbox_id: &'static str,
        #[serde(rename = "UserTokens")]
        user_tokens: [String; 1],
    }

    #[derive(Serialize)]
    struct XstsRequest {
        #[serde(rename = "Properties")]
        properties: Properties,
        #[serde(rename = "RelyingParty")]
        relying_party: &'static str,
        #[serde(rename = "TokenType")]
        token_type: &'static str,
    }

    let (status, bytes) = post_json(
        client,
        XBOX_XSTS_AUTHORIZE_URL,
        &XstsRequest {
            properties: Properties {
                sandbox_id: "RETAIL",
                user_tokens: [xbox_token],
            },
            relying_party: "rp://api.minecraftservices.com/",
            token_type: "JWT",
        },
    )
    .await?;
    if status == StatusCode::UNAUTHORIZED {
        return Err(parse_xsts_unauthorized(&bytes));
    }
    if !status.is_success() {
        return Err(MinecraftExchangeError::HttpStatus {
            status,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        });
    }

    let response: XboxAuthResponse = serde_json::from_slice(&bytes)?;
    Ok(response.token)
}

fn parse_xsts_unauthorized(bytes: &[u8]) -> MinecraftExchangeError {
    match serde_json::from_slice::<XboxErrorResponse>(bytes) {
        Ok(error) => match error.code {
            XERR_NO_XBOX => MinecraftExchangeError::NoXbox,
            XERR_ADD_TO_FAMILY => MinecraftExchangeError::AddToFamily,
            code => MinecraftExchangeError::XboxLive { code },
        },
        Err(source) => MinecraftExchangeError::Decode(source),
    }
}

async fn post_json<T: Serialize>(
    client: &Client,
    url: &str,
    body: &T,
) -> std::result::Result<(StatusCode, Vec<u8>), MinecraftExchangeError> {
    let payload = serde_json::to_vec(body)?;
    let response = client
        .post(url)
        .header(CONTENT_TYPE, "application/json")
        .header(ACCEPT, "application/json")
        .body(payload)
        .send()
        .await?;
    let status = response.status();
    let bytes = response.bytes().await?.to_vec();
    Ok((status, bytes))
}

async fn fetch_minecraft_profile(
    client: &Client,
    access_token: &str,
) -> Result<MinecraftProfileResponse> {
    let bytes = client
        .get(MINECRAFT_PROFILE_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|source| Error::ProfileRequest { source })?
        .error_for_status()
        .map_err(|source| Error::ProfileStatus { source })?
        .bytes()
        .await
        .map_err(|source| Error::ProfileRequest { source })?;
    serde_json::from_slice(&bytes).map_err(|source| Error::ProfileDecode { source })
}

async fn send_texture_request(
    request: reqwest::RequestBuilder,
    operation: &'static str,
) -> Result<()> {
    let response = request
        .send()
        .await
        .map_err(|source| Error::TextureRequest { operation, source })?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|source| Error::TextureRequest { operation, source })?;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    Err(Error::TextureStatus {
        operation,
        status,
        body,
    })
}

fn xuid_from_access_token(access_token: &str) -> Result<String> {
    let mut parts = access_token.split('.');
    let (Some(_header), Some(payload), Some(_signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Error::XuidDecode {
            source: XuidDecodeError::MalformedToken,
        });
    };

    let payload = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|source| Error::XuidDecode {
            source: XuidDecodeError::Payload(source),
        })?;
    let claims: MinecraftAccessTokenClaims =
        serde_json::from_slice(&payload).map_err(|source| Error::XuidDecode {
            source: XuidDecodeError::Claims(source),
        })?;

    if claims.xuid.is_empty() {
        return Err(Error::XuidMissing);
    }
    Ok(claims.xuid)
}

fn profile_textures(profile: MinecraftProfileResponse) -> Result<ProfileTextures> {
    Ok(ProfileTextures {
        skin: active_skin(profile.skins)?,
        capes: profile.capes.into_iter().map(cape_from).collect(),
        uploadable: vec![TextureType::Skin],
    })
}

fn active_skin(skins: Vec<MinecraftTexture>) -> Result<Option<Skin>> {
    skins
        .into_iter()
        .find(|texture| texture.state.eq_ignore_ascii_case("ACTIVE"))
        .map(skin_from)
        .transpose()
}

fn skin_from(texture: MinecraftTexture) -> Result<Skin> {
    let variant = texture.variant.unwrap_or_default();
    let model = match variant.to_ascii_lowercase().as_str() {
        "" | "classic" => SkinModel::Classic,
        "slim" => SkinModel::Slim,
        _ => return Err(Error::TextureModelUnknown { model: variant }),
    };
    Ok(Skin {
        url: texture.url,
        model,
    })
}

fn cape_from(texture: MinecraftTexture) -> Cape {
    Cape {
        id: texture.id,
        alias: texture.alias,
        url: texture.url,
        active: texture.state.eq_ignore_ascii_case("ACTIVE"),
    }
}

fn encode_form_body(fields: &[(&str, &str)]) -> String {
    let mut encoded = String::new();
    for (index, (key, value)) in fields.iter().enumerate() {
        if index > 0 {
            encoded.push('&');
        }
        push_form_component(&mut encoded, key);
        encoded.push('=');
        push_form_component(&mut encoded, value);
    }
    encoded
}

fn push_form_component(out: &mut String, input: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0F) as usize] as char);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use reqwest::StatusCode;

    use crate::auth::error::{MicrosoftOAuthError, MinecraftExchangeError};

    use super::{
        encode_form_body, parse_oauth_error, parse_xsts_unauthorized, xuid_from_access_token,
    };

    fn access_token(claims: &str) -> String {
        format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#),
            URL_SAFE_NO_PAD.encode(claims),
            URL_SAFE_NO_PAD.encode("signature"),
        )
    }

    #[test]
    fn decodes_xuid_from_minecraft_access_token() {
        let token = access_token(r#"{"xuid":"2535"}"#);
        assert_eq!(xuid_from_access_token(&token).unwrap(), "2535");
    }

    #[test]
    fn rejects_malformed_minecraft_access_token() {
        assert!(xuid_from_access_token("not-a-jwt").is_err());
    }

    #[test]
    fn encodes_application_x_www_form_urlencoded_body() {
        let encoded = encode_form_body(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("scope", "XboxLive.signin offline_access"),
        ]);
        assert_eq!(
            encoded,
            "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code&scope=XboxLive.signin+offline_access"
        );
    }

    #[test]
    fn parses_known_oauth_and_xsts_errors() {
        assert!(matches!(
            parse_oauth_error(StatusCode::BAD_REQUEST, br#"{"error":"expired_token"}"#),
            MicrosoftOAuthError::ExpiredToken
        ));
        assert!(matches!(
            parse_oauth_error(StatusCode::BAD_REQUEST, br#"{"error":"access_denied"}"#),
            MicrosoftOAuthError::AccessDenied
        ));
        assert!(matches!(
            parse_xsts_unauthorized(br#"{"XErr":2148916233}"#),
            MinecraftExchangeError::NoXbox
        ));
        assert!(matches!(
            parse_xsts_unauthorized(br#"{"XErr":2148916238}"#),
            MinecraftExchangeError::AddToFamily
        ));
        assert!(matches!(
            parse_xsts_unauthorized(br#"{"XErr":42}"#),
            MinecraftExchangeError::XboxLive { code: 42 }
        ));
    }
}
