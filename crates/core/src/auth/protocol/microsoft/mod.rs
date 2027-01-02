mod oauth;
mod profile;
mod xbox;

use std::time::{SystemTime, UNIX_EPOCH};

use crate::auth::error::{Error, Result};
use crate::auth::texture::{ProfileTextures, SkinModel};
use crate::http::{HttpClientError, SwappableClient};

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
        oauth::request_device_code(&client, client_id)
            .await
            .map_err(|source| Error::DeviceCodeRequest { source })
    }

    pub(crate) async fn exchange_device_code(
        &self,
        client_id: &str,
        device: &DeviceAuthorization,
    ) -> Result<ExchangedMinecraftSession> {
        let oauth_client = self.http_client.no_redirect_client();
        let token = oauth::poll_device_token(&oauth_client, client_id, device)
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
        let token = oauth::refresh_access_token(&oauth_client, client_id, existing_refresh_token)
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
        let response = profile::fetch_minecraft_profile(&client, access_token).await?;
        profile::profile_textures(response)
    }

    pub(crate) async fn upload_skin(
        &self,
        access_token: &str,
        image: Vec<u8>,
        model: SkinModel,
    ) -> Result<()> {
        let client = self.http_client.client();
        profile::upload_skin(&client, access_token, image, model).await
    }

    pub(crate) async fn delete_skin(&self, access_token: &str) -> Result<()> {
        let client = self.http_client.client();
        profile::delete_skin(&client, access_token).await
    }

    pub(crate) async fn select_cape(
        &self,
        access_token: &str,
        cape_id: Option<String>,
    ) -> Result<()> {
        let client = self.http_client.client();
        profile::select_cape(&client, access_token, cape_id).await
    }

    async fn exchange_microsoft_token(
        &self,
        microsoft_access_token: &str,
        refresh_token: String,
        existing_xuid: Option<String>,
    ) -> Result<ExchangedMinecraftSession> {
        let client = self.http_client.client();
        let mc_token = xbox::exchange_for_minecraft_token(&client, microsoft_access_token)
            .await
            .map_err(|source| Error::MinecraftExchange { source })?;
        let minecraft_profile =
            profile::fetch_minecraft_profile(&client, &mc_token.access_token).await?;
        let xuid = existing_xuid.filter(|xuid| !xuid.is_empty()).or_else(|| {
            match xbox::xuid_from_access_token(&mc_token.access_token) {
                Ok(xuid) => Some(xuid),
                Err(error) => {
                    tracing::warn!(%error, "failed to extract XUID from Minecraft access token");
                    None
                }
            }
        });

        Ok(ExchangedMinecraftSession {
            username: minecraft_profile.name,
            uuid: minecraft_profile.id,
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
