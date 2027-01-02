use std::{collections::HashMap, path::Path};

use elemental_core::auth::credential::{Credential, CredentialKind};
use elemental_schema::mojang::piston::PistonMetaData;

use super::classpath::{classpath_separator, join_classpath};

/// Resolved absolute paths supplied when populating launch template variables.
#[derive(Clone, Copy, Debug)]
pub(super) struct LaunchContextPaths<'a> {
    pub(super) game_directory: &'a Path,
    pub(super) assets_root: &'a Path,
    pub(super) libraries_root: &'a Path,
    pub(super) natives_directory: &'a Path,
}

/// Caller-supplied Quick Play placeholder overrides for Minecraft launch templates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuickPlayVariables {
    pub path: Option<String>,
    pub singleplayer: Option<String>,
    pub multiplayer: Option<String>,
    pub realms: Option<String>,
}

/// Caller-supplied launch template variable overrides.
///
/// Build-time environment variables (paths, credentials, classpath, version metadata)
/// are derived internally by [`super::builder::VersionJsonLaunchBuilder`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchVariableOverrides {
    pub client_id: Option<String>,
    pub resolution: Option<(String, String)>,
    pub launcher: Option<(String, String)>,
    pub quick_play: Option<QuickPlayVariables>,
}

#[derive(Clone, Debug)]
pub struct LauncherVariables {
    auth_player_name: String,
    version_name: String,
    game_directory: String,
    assets_root: String,
    assets_index_name: String,
    auth_uuid: String,
    auth_access_token: String,
    // Legacy 1.7-era launchers still expect this placeholder to be a JSON object string.
    user_properties: String,
    clientid: String,
    auth_xuid: String,
    user_type: UserType,
    version_type: String,
    resolution_width: String,
    resolution_height: String,
    quick_play_path: Option<String>,
    quick_play_singleplayer: Option<String>,
    quick_play_multiplayer: Option<String>,
    quick_play_realms: Option<String>,
    natives_directory: String,
    launcher_name: String,
    launcher_version: String,
    library_directory: String,
    classpath_separator: String,
    classpath: String,
}

impl Default for LauncherVariables {
    fn default() -> Self {
        Self {
            auth_player_name: Default::default(),
            version_name: Default::default(),
            game_directory: Default::default(),
            assets_root: Default::default(),
            assets_index_name: Default::default(),
            auth_uuid: Default::default(),
            auth_access_token: Default::default(),
            user_properties: "{}".to_owned(),
            clientid: Default::default(),
            auth_xuid: Default::default(),
            user_type: UserType::Msa,
            version_type: Default::default(),
            resolution_width: "854".to_owned(),
            resolution_height: "480".to_owned(),
            quick_play_path: Default::default(),
            quick_play_singleplayer: Default::default(),
            quick_play_multiplayer: Default::default(),
            quick_play_realms: Default::default(),
            natives_directory: Default::default(),
            launcher_name: "Elemental".to_owned(),
            launcher_version: env!("CARGO_PKG_VERSION").to_owned(),
            library_directory: Default::default(),
            classpath_separator: classpath_separator().to_owned(),
            classpath: Default::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum UserType {
    Legacy,
    Msa,
    Mojang,
}

impl UserType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::Msa => "msa",
            Self::Mojang => "mojang",
        }
    }
}

impl LauncherVariables {
    /// Builds launch template variables from caller-supplied overrides and framework defaults.
    pub fn from_overrides(overrides: LaunchVariableOverrides) -> Self {
        let mut variables = Self::default();
        if let Some(client_id) = overrides.client_id {
            variables.clientid = client_id;
        }
        if let Some((width, height)) = overrides.resolution {
            variables.resolution_width = width;
            variables.resolution_height = height;
        }
        if let Some((name, version)) = overrides.launcher {
            variables.launcher_name = name;
            variables.launcher_version = version;
        }
        if let Some(quick_play) = overrides.quick_play {
            variables.quick_play_path = quick_play.path;
            variables.quick_play_singleplayer = quick_play.singleplayer;
            variables.quick_play_multiplayer = quick_play.multiplayer;
            variables.quick_play_realms = quick_play.realms;
        }
        variables
    }

    pub(super) fn populate_launch_context(
        &mut self,
        metadata: &PistonMetaData,
        credential: &Credential,
        version_name: String,
        paths: LaunchContextPaths<'_>,
    ) {
        if self.auth_player_name.is_empty() {
            self.auth_player_name = credential.username.clone();
        }
        self.version_name = version_name;
        self.game_directory = paths.game_directory.to_string_lossy().to_string();
        self.assets_root = paths.assets_root.to_string_lossy().to_string();
        self.assets_index_name = metadata.assets.clone();
        self.auth_uuid = credential.uuid.clone();
        self.auth_access_token = credential.access_token.clone();
        self.user_type = match credential.kind {
            CredentialKind::Legacy => UserType::Legacy,
            CredentialKind::Mojang => UserType::Mojang,
            CredentialKind::Msa => UserType::Msa,
        };
        if self.clientid.is_empty() {
            self.clientid = credential.client_id.clone().unwrap_or_default();
        }
        if self.auth_xuid.is_empty() {
            self.auth_xuid = credential.xuid.clone().unwrap_or_default();
        }
        self.version_type = metadata.release_type.clone();
        self.library_directory = paths.libraries_root.to_string_lossy().to_string();
        self.classpath_separator = classpath_separator().to_owned();
        self.natives_directory = paths.natives_directory.to_string_lossy().to_string();
    }

    pub(super) fn apply_classpath(&mut self, entries: Vec<std::path::PathBuf>) {
        self.classpath = join_classpath(
            entries
                .into_iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect(),
        );
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        Some(match key {
            "auth_player_name" => &self.auth_player_name,
            "version_name" => &self.version_name,
            "game_directory" => &self.game_directory,
            "assets_root" => &self.assets_root,
            "assets_index_name" => &self.assets_index_name,
            "auth_uuid" => &self.auth_uuid,
            "auth_access_token" => &self.auth_access_token,
            "user_properties" => &self.user_properties,
            "clientid" => &self.clientid,
            "auth_xuid" => &self.auth_xuid,
            "user_type" => self.user_type.as_str(),
            "version_type" => &self.version_type,
            "resolution_width" => &self.resolution_width,
            "resolution_height" => &self.resolution_height,
            "quickPlayPath" => self.quick_play_path.as_deref()?,
            "quickPlaySingleplayer" => self.quick_play_singleplayer.as_deref()?,
            "quickPlayMultiplayer" => self.quick_play_multiplayer.as_deref()?,
            "quickPlayRealms" => self.quick_play_realms.as_deref()?,
            "natives_directory" => &self.natives_directory,
            "launcher_name" => &self.launcher_name,
            "launcher_version" => &self.launcher_version,
            "library_directory" => &self.library_directory,
            "classpath_separator" => &self.classpath_separator,
            "classpath" => &self.classpath,
            _ => return None,
        })
    }

    pub fn apply(&self, args: &[String]) -> Vec<String> {
        args.iter()
            .map(|value| replace_variables(value, self, None))
            .collect()
    }

    pub fn apply_with(
        &self,
        args: &[String],
        extra_variables: &HashMap<String, String>,
    ) -> Vec<String> {
        args.iter()
            .map(|value| replace_variables(value, self, Some(extra_variables)))
            .collect()
    }
}

fn replace_variables(
    value: &str,
    variables: &LauncherVariables,
    extra_variables: Option<&HashMap<String, String>>,
) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;

    while let Some(start) = rest.find("${") {
        output.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find('}') else {
            output.push_str(&rest[start..]);
            return output;
        };
        let key = &after_open[..end];
        let replacement = extra_variables
            .and_then(|extra| extra.get(key).map(String::as_str))
            .or_else(|| variables.get(key));
        match replacement {
            Some(replacement) => output.push_str(replacement),
            None => output.push_str(&rest[start..start + 2 + end + 1]),
        }
        rest = &after_open[end + 1..];
    }

    output.push_str(rest);
    output
}
