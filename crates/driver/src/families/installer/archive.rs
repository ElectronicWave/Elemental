use std::path::Path;

use crate::error::Result;
use elemental_infra::jar::{JarFile, OpenedJar};
use serde::de::DeserializeOwned;

pub struct OpenedInstallerArchive<'a, 'b> {
    jar: &'a mut OpenedJar<'b>,
}

impl OpenedInstallerArchive<'_, '_> {
    pub fn read_bytes(&mut self, name: &str) -> Result<Vec<u8>> {
        Ok(self.jar.by_name_bytes(normalize_entry_name(name))?)
    }

    pub fn read_json<T>(&mut self, name: &str) -> Result<T>
    where
        T: DeserializeOwned,
    {
        Ok(serde_json::from_slice(&self.read_bytes(name)?)?)
    }

    pub fn extract_maven_artifacts(&mut self, dest: &Path) -> Result<()> {
        self.jar.extract_prefixed_blocking("maven", dest)?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct InstallerArchive<P: AsRef<Path>> {
    jar: JarFile<P>,
}

impl<P: AsRef<Path>> InstallerArchive<P> {
    pub fn new(path: P) -> Self {
        Self {
            jar: JarFile::new(path),
        }
    }

    pub fn with_open_blocking<T>(
        &self,
        operation: impl FnOnce(&mut OpenedInstallerArchive<'_, '_>) -> Result<T>,
    ) -> Result<T> {
        let mut outcome: Option<Result<T>> = None;
        self.jar.with_open_blocking(|jar| {
            let mut opened = OpenedInstallerArchive { jar };
            outcome = Some(operation(&mut opened));
            Ok(())
        })?;
        outcome.expect("installer archive callback always runs")
    }

    pub fn read_bytes(&self, name: &str) -> Result<Vec<u8>> {
        Ok(self.jar.by_name_bytes(normalize_entry_name(name))?)
    }

    pub fn read_string(&self, name: &str) -> Result<String> {
        Ok(self.jar.by_name_string(normalize_entry_name(name))?)
    }

    pub fn read_json<T>(&self, name: &str) -> Result<T>
    where
        T: DeserializeOwned,
    {
        Ok(serde_json::from_slice(&self.read_bytes(name)?)?)
    }

    pub(crate) async fn extract_entry(&self, name: &str, destination: &Path) -> Result<()>
    where
        P: Clone + Send + 'static,
    {
        let archive = self.clone();
        let name = name.to_owned();
        let destination = destination.to_path_buf();
        tokio::task::spawn_blocking(move || {
            let bytes = archive.read_bytes(name.as_str())?;
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(destination, bytes)?;
            Ok(())
        })
        .await?
    }

    pub async fn extract_maven_artifacts(&self, dest: &Path) -> Result<()>
    where
        P: Clone + Send + 'static,
    {
        self.jar.extract_prefixed("maven", dest).await?;
        Ok(())
    }
}

fn normalize_entry_name(name: &str) -> &str {
    name.trim_start_matches('/')
}
