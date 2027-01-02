use reqwest::Client;
use reqwest::header::CONTENT_TYPE;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};

use crate::auth::error::{Error, Result};
use crate::auth::texture::{Cape, ProfileTextures, Skin, SkinModel, TextureType};

const MINECRAFT_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MINECRAFT_SKIN_UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const MINECRAFT_ACTIVE_SKIN_URL: &str =
    "https://api.minecraftservices.com/minecraft/profile/skins/active";
const MINECRAFT_ACTIVE_CAPE_URL: &str =
    "https://api.minecraftservices.com/minecraft/profile/capes/active";

#[derive(Debug, Deserialize)]
pub(super) struct MinecraftProfileResponse {
    pub(super) id: String,
    pub(super) name: String,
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

pub(super) async fn fetch_minecraft_profile(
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

pub(super) async fn upload_skin(
    client: &Client,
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
        client
            .post(MINECRAFT_SKIN_UPLOAD_URL)
            .bearer_auth(access_token)
            .multipart(form),
        "upload skin",
    )
    .await
}

pub(super) async fn delete_skin(client: &Client, access_token: &str) -> Result<()> {
    send_texture_request(
        client
            .delete(MINECRAFT_ACTIVE_SKIN_URL)
            .bearer_auth(access_token),
        "delete skin",
    )
    .await
}

pub(super) async fn select_cape(
    client: &Client,
    access_token: &str,
    cape_id: Option<String>,
) -> Result<()> {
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

pub(super) fn profile_textures(profile: MinecraftProfileResponse) -> Result<ProfileTextures> {
    Ok(ProfileTextures {
        skin: active_skin(profile.skins)?,
        capes: profile.capes.into_iter().map(cape_from).collect(),
        uploadable: vec![TextureType::Skin],
    })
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
