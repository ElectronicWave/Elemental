use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde::Deserialize;

use crate::auth::error::MicrosoftOAuthError;

use super::DeviceAuthorization;

const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MSA_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";

const DEVICE_CODE_SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_CODE_GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const DEFAULT_DEVICE_POLL_INTERVAL_SECS: u64 = 5;
const SLOW_DOWN_INTERVAL_INCREMENT_SECS: u64 = 5;

#[derive(Debug, Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub(super) struct OAuthTokenResponse {
    pub(super) access_token: String,
    pub(super) refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OAuthErrorBody {
    error: String,
    error_description: Option<String>,
}

pub(super) async fn request_device_code(
    client: &Client,
    client_id: &str,
) -> std::result::Result<DeviceAuthorization, MicrosoftOAuthError> {
    let response: DeviceCodeResponse = post_oauth_form(
        client,
        DEVICE_CODE_URL,
        &[("client_id", client_id), ("scope", DEVICE_CODE_SCOPE)],
    )
    .await?;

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

pub(super) async fn refresh_access_token(
    client: &Client,
    client_id: &str,
    existing_refresh_token: &str,
) -> std::result::Result<OAuthTokenResponse, MicrosoftOAuthError> {
    post_oauth_form(
        client,
        MSA_TOKEN_URL,
        &[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", existing_refresh_token),
        ],
    )
    .await
}

pub(super) async fn poll_device_token(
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
    use reqwest::StatusCode;

    use crate::auth::error::MicrosoftOAuthError;

    use super::{encode_form_body, parse_oauth_error};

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
    fn parses_known_oauth_errors() {
        assert!(matches!(
            parse_oauth_error(StatusCode::BAD_REQUEST, br#"{"error":"expired_token"}"#),
            MicrosoftOAuthError::ExpiredToken
        ));
        assert!(matches!(
            parse_oauth_error(StatusCode::BAD_REQUEST, br#"{"error":"access_denied"}"#),
            MicrosoftOAuthError::AccessDenied
        ));
    }
}
