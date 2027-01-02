use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};

use crate::auth::error::{Error, MinecraftExchangeError, Result, XuidDecodeError};

const XBOX_USER_AUTHENTICATE_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XBOX_XSTS_AUTHORIZE_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MINECRAFT_LOGIN_WITH_XBOX_URL: &str =
    "https://api.minecraftservices.com/authentication/login_with_xbox";

const XERR_NO_XBOX: u32 = 2_148_916_233;
const XERR_ADD_TO_FAMILY: u32 = 2_148_916_238;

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
pub(super) struct MinecraftAuthResponse {
    pub(super) access_token: String,
    pub(super) expires_in: u32,
}

#[derive(Debug, Deserialize)]
struct MinecraftAccessTokenClaims {
    xuid: String,
}

pub(super) async fn exchange_for_minecraft_token(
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

pub(super) fn xuid_from_access_token(access_token: &str) -> Result<String> {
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

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    use crate::auth::error::MinecraftExchangeError;

    use super::{parse_xsts_unauthorized, xuid_from_access_token};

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
    fn parses_known_xsts_errors() {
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
