#[cfg(feature = "microsoft-auth")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MicrosoftOAuthError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("HTTP status {status}: {body}")]
    HttpStatus {
        status: reqwest::StatusCode,
        body: String,
    },

    #[error("decode Microsoft OAuth response failed: {0}")]
    Decode(#[from] serde_json::Error),

    #[error("Microsoft device authorization expired")]
    ExpiredToken,

    #[error("Microsoft authorization was denied")]
    AccessDenied,

    #[error("Microsoft OAuth error '{error}'{}", format_oauth_description(description.as_deref()))]
    Provider {
        error: String,
        description: Option<String>,
    },
}

#[cfg(feature = "microsoft-auth")]
fn format_oauth_description(description: Option<&str>) -> String {
    match description {
        Some(description) if !description.is_empty() => format!(": {description}"),
        _ => String::new(),
    }
}

#[cfg(feature = "microsoft-auth")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MinecraftExchangeError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("HTTP status {status}: {body}")]
    HttpStatus {
        status: reqwest::StatusCode,
        body: String,
    },

    #[error("decode Minecraft authentication response failed: {0}")]
    Decode(#[from] serde_json::Error),

    #[error("Microsoft account has no Xbox Live profile")]
    NoXbox,

    #[error("minor account must be added to a Microsoft family")]
    AddToFamily,

    #[error("Xbox Live authentication failed with error code {code}")]
    XboxLive { code: u32 },

    #[error("Xbox Live response is missing required claims")]
    MissingClaims,

    #[error("Minecraft authentication response returned an empty access token")]
    EmptyAccessToken,
}

#[cfg(feature = "microsoft-auth")]
#[derive(Debug, thiserror::Error)]
pub enum XuidDecodeError {
    #[error("Minecraft access token is not a three-part JWT")]
    MalformedToken,

    #[error("decode Minecraft access token payload failed")]
    Payload(#[from] base64::DecodeError),

    #[error("parse Minecraft access token claims failed")]
    Claims(#[from] serde_json::Error),
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[cfg(feature = "microsoft-auth")]
    #[error("build HTTP client failed")]
    HttpClientBuild {
        #[source]
        source: reqwest::Error,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("request device code failed")]
    DeviceCodeRequest {
        #[source]
        source: MicrosoftOAuthError,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("request device access token failed")]
    DeviceTokenRequest {
        #[source]
        source: MicrosoftOAuthError,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("refresh Microsoft access token failed")]
    RefreshTokenRequest {
        #[source]
        source: MicrosoftOAuthError,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("exchange Microsoft token for Minecraft token failed")]
    MinecraftExchange {
        #[source]
        source: MinecraftExchangeError,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("send Minecraft profile request failed")]
    ProfileRequest {
        #[source]
        source: reqwest::Error,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("Minecraft profile request returned an unsuccessful status")]
    ProfileStatus {
        #[source]
        source: reqwest::Error,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("Microsoft OAuth response contains no refresh token")]
    MicrosoftRefreshTokenMissing,

    #[cfg(feature = "microsoft-auth")]
    #[error("decode XUID from Minecraft access token failed")]
    XuidDecode {
        #[source]
        source: XuidDecodeError,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("Minecraft access token contains no XUID")]
    XuidMissing,

    #[cfg(feature = "microsoft-auth")]
    #[error("decode Minecraft profile response failed")]
    ProfileDecode {
        #[source]
        source: serde_json::Error,
    },

    #[error("encode account failed")]
    AccountEncode {
        #[source]
        source: serde_json::Error,
    },

    #[error("texture operation '{operation}' is not supported for this account")]
    TextureUnsupported { operation: &'static str },

    #[error(
        "account type does not match provider '{expected_authorizer}' (found '{actual_authorizer}')"
    )]
    AccountTypeMismatch {
        expected_authorizer: &'static str,
        actual_authorizer: String,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("send texture request for '{operation}' failed")]
    TextureRequest {
        operation: &'static str,
        #[source]
        source: reqwest::Error,
    },

    #[cfg(feature = "microsoft-auth")]
    #[error("texture request for '{operation}' returned {status}: {body}")]
    TextureStatus {
        operation: &'static str,
        status: reqwest::StatusCode,
        body: String,
    },

    #[error("unknown skin model '{model}'")]
    TextureModelUnknown { model: String },

    #[cfg(feature = "microsoft-auth")]
    #[error("verification handler failed")]
    VerificationHandler {
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    #[cfg(feature = "yggdrasil-auth")]
    #[error("Yggdrasil request failed")]
    Yggdrasil {
        #[source]
        source: nidhogg::error::NidhoggError,
    },

    #[cfg(feature = "yggdrasil-auth")]
    #[error("Yggdrasil authentication response contains no Minecraft profile")]
    YggdrasilProfileMissing,

    #[cfg(feature = "yggdrasil-auth")]
    #[error("Yggdrasil account has no base URL")]
    YggdrasilBaseUrlMissing,

    #[cfg(feature = "yggdrasil-auth")]
    #[error("parse Yggdrasil profile textures failed")]
    YggdrasilTexture {
        #[source]
        source: nidhogg::types::profile::ProfilePropertyError,
    },
}

pub type Result<T> = std::result::Result<T, Error>;
