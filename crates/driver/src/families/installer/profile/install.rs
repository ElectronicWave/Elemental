use std::path::Path;

use elemental_infra::downloader::{DownloadBatch, DownloadSession};
use elemental_schema::forge::ForgeInstallerProfile;

use crate::{
    error::{Error, Result},
    families::{
        installer::{InstallerArchive, InstallerArtifact},
        version_json::InstanceStorage,
    },
};

use super::{InstallerPersistedState, InstallerStatePaths, state::read_embedded_version};

pub async fn prepare_installer_state(
    session: &DownloadSession,
    installer_artifact: &InstallerArtifact,
    instance: &InstanceStorage,
    libraries_root: &Path,
    family_name: &str,
    validate_profile: impl FnOnce(&ForgeInstallerProfile) -> Result<()> + Send + 'static,
) -> Result<InstallerPersistedState> {
    download_installer(session, installer_artifact, family_name).await?;

    let archive = InstallerArchive::new(installer_artifact.path.clone());
    let state_paths = InstallerStatePaths::new(instance, family_name)?;
    let libraries_root = libraries_root.to_path_buf();
    let family_name_owned = family_name.to_owned();

    let (install_profile, embedded_version) = tokio::task::spawn_blocking(move || {
        archive.with_open_blocking(|opened| {
            let install_profile = opened
                .read_json::<ForgeInstallerProfile>("install_profile.json")
                .map_err(|source| Error::ReadInstallerProfile {
                    family_name: family_name_owned.clone(),
                    source: Box::new(source),
                })?;
            validate_profile(&install_profile)?;
            let embedded_version =
                read_embedded_version(opened, &install_profile, &family_name_owned)?;
            opened
                .extract_maven_artifacts(&libraries_root)
                .map_err(|source| Error::ExtractInstallerMavenArtifacts {
                    family_name: family_name_owned,
                    source: Box::new(source),
                })?;
            Ok((install_profile, embedded_version))
        })
    })
    .await??;

    state_paths
        .persist_install_profile(&install_profile)
        .await?;
    state_paths
        .persist_embedded_version(embedded_version.as_deref())
        .await?;

    Ok(InstallerPersistedState {
        install_profile,
        embedded_version,
    })
}

async fn download_installer(
    session: &DownloadSession,
    installer_artifact: &InstallerArtifact,
    family_name: &str,
) -> Result<()> {
    session
        .submit(DownloadBatch::new(vec![installer_artifact.download_task()]).group("installer"))
        .await
        .map_err(|source| Error::DownloadInstaller {
            family_name: family_name.to_owned(),
            source: Box::new(source),
        })?;
    session
        .success()
        .await
        .map_err(|source| Error::DownloadInstaller {
            family_name: family_name.to_owned(),
            source: Box::new(source),
        })
}
