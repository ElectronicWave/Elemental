pub use crate::auth::accounts::microsoft::MICROSOFT_AUTHORIZER_ID;
use crate::auth::accounts::microsoft::MicrosoftAccount;
use crate::auth::authorizers::Authorizer;
use crate::auth::error::{Error, Result};
use crate::auth::protocol::microsoft::MicrosoftAuthClient;
use crate::http::SwappableClient;

/// Result returned by [`MicrosoftAuthorizer::verification_handler`].
pub type VerificationHandlerResult =
    std::result::Result<(), Box<dyn std::error::Error + Send + Sync>>;

pub struct MicrosoftAuthorizer {
    pub client_id: String,
    /// Receives the verification URI and user code. Returning an error aborts authorization.
    pub verification_handler:
        Box<dyn Fn(String, String) -> VerificationHandlerResult + Send + Sync>,
    http_client: Option<SwappableClient>,
}

impl MicrosoftAuthorizer {
    pub fn new(
        client_id: String,
        verification_handler: impl Fn(String, String) -> VerificationHandlerResult
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            client_id,
            verification_handler: Box::new(verification_handler),
            http_client: None,
        }
    }

    /// Configures the [`SwappableClient`] used for Microsoft OAuth and Minecraft API calls.
    pub fn with_http_client(mut self, http_client: SwappableClient) -> Self {
        self.http_client = Some(http_client);
        self
    }

    fn auth_client(&self) -> Result<MicrosoftAuthClient> {
        match &self.http_client {
            Some(client) => Ok(MicrosoftAuthClient::new(client.clone())),
            None => MicrosoftAuthClient::try_default(),
        }
    }
}

impl Authorizer for MicrosoftAuthorizer {
    type Account = MicrosoftAccount;

    async fn authorize(&self) -> Result<Self::Account> {
        let client = self.auth_client()?;
        let device = client.request_device_code(&self.client_id).await?;

        // Handle it outside to allow custom UX. A handler error aborts authorization.
        (self.verification_handler)(device.verification_uri.clone(), device.user_code.clone())
            .map_err(|source| Error::VerificationHandler { source })?;

        let session = client
            .exchange_device_code(&self.client_id, &device)
            .await?;

        Ok(MicrosoftAccount::from_session(&self.client_id, session))
    }

    fn id() -> &'static str {
        MICROSOFT_AUTHORIZER_ID
    }

    fn name() -> &'static str {
        "Microsoft"
    }
}
