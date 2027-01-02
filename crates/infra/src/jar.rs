use std::{
    ffi::OsStr,
    fs::{File, create_dir_all},
    io::{self, Cursor, Read, Seek},
    path::{Path, PathBuf},
};

use zip::ZipArchive;

use crate::error::Result;

#[cfg(unix)]
use std::{
    ffi::OsString,
    os::unix::{ffi::OsStringExt, fs::PermissionsExt},
    path::Component,
};

trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

pub struct OpenedJar<'a> {
    archive: ZipArchive<&'a mut dyn ReadSeek>,
}

impl OpenedJar<'_> {
    pub fn by_name_bytes(&mut self, name: &str) -> Result<Vec<u8>> {
        read_entry_bytes(&mut self.archive, name)
    }

    pub fn by_name_string(&mut self, name: &str) -> Result<String> {
        Ok(String::from_utf8(self.by_name_bytes(name)?)?)
    }

    pub fn extract_prefixed_blocking(&mut self, prefix: &str, dest: &Path) -> Result<Vec<PathBuf>> {
        let normalized_prefix = PathBuf::from(prefix.trim_matches('/'));
        extract_archive_entries(&mut self.archive, dest, &mut |relative_path| {
            let Ok(stripped) = relative_path.strip_prefix(&normalized_prefix) else {
                return None;
            };
            if stripped.as_os_str().is_empty() {
                return None;
            }
            Some(stripped.to_path_buf())
        })
    }
}

#[derive(Debug, Clone)]
pub struct JarFile<P: AsRef<Path>> {
    path: P,
}

#[derive(Debug, Clone, Copy)]
pub struct JarBytes<'a> {
    bytes: &'a [u8],
}

impl<P: AsRef<Path>> JarFile<P> {
    pub fn new(path: P) -> Self {
        Self { path }
    }

    pub fn with_open_blocking<T>(
        &self,
        operation: impl FnOnce(&mut OpenedJar<'_>) -> Result<T>,
    ) -> Result<T> {
        let mut file = File::open(self.path.as_ref())?;
        let reader: &mut dyn ReadSeek = &mut file;
        let mut opened = OpenedJar {
            archive: ZipArchive::new(reader)?,
        };
        operation(&mut opened)
    }

    pub fn extract_blocking<S: AsRef<OsStr> + ?Sized>(&self, dest: &S) -> Result<()> {
        extract_blocking_path(self.path.as_ref(), Path::new(dest))
    }

    pub fn extract_missing_blocking<S, F>(&self, dest: &S, include: F) -> Result<Vec<PathBuf>>
    where
        S: AsRef<OsStr> + ?Sized,
        F: Fn(&Path) -> bool,
    {
        extract_missing_blocking_path(self.path.as_ref(), Path::new(dest), &include)
    }

    pub fn by_name_bytes(&self, name: &str) -> Result<Vec<u8>> {
        by_name_bytes_path(self.path.as_ref(), name)
    }

    pub fn by_name_string(&self, name: &str) -> Result<String> {
        Ok(String::from_utf8(self.by_name_bytes(name)?)?)
    }

    pub fn extract_prefixed_blocking(&self, prefix: &str, dest: &Path) -> Result<Vec<PathBuf>> {
        extract_prefixed_blocking_path(self.path.as_ref(), prefix, dest)
    }

    pub async fn extract_prefixed(&self, prefix: &str, dest: &Path) -> Result<Vec<PathBuf>>
    where
        P: Clone + Send + 'static,
    {
        let path = self.path.as_ref().to_path_buf();
        let prefix = prefix.to_owned();
        let dest = dest.to_path_buf();
        tokio::task::spawn_blocking(move || extract_prefixed_blocking_path(&path, &prefix, &dest))
            .await?
    }
}

impl<'a> JarBytes<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    pub fn by_name_bytes(&self, name: &str) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(self.bytes);
        read_archive_entry_bytes(&mut cursor, name)
    }

    pub fn by_name_string(&self, name: &str) -> Result<String> {
        Ok(String::from_utf8(self.by_name_bytes(name)?)?)
    }
}

fn extract_blocking_path(path: &Path, destination: &Path) -> Result<()> {
    let mut file = File::open(path)?;
    extract_entries_blocking(&mut file, destination, &mut |relative_path| {
        if relative_path.starts_with("META-INF") {
            return None;
        }
        Some(relative_path.to_path_buf())
    })?;
    Ok(())
}

fn extract_missing_blocking_path(
    path: &Path,
    destination: &Path,
    include: &dyn Fn(&Path) -> bool,
) -> Result<Vec<PathBuf>> {
    let mut file = File::open(path)?;
    extract_entries_blocking(&mut file, destination, &mut |relative_path| {
        if !include(relative_path) {
            return None;
        }
        if destination.join(relative_path).symlink_metadata().is_ok() {
            return None;
        }
        Some(relative_path.to_path_buf())
    })
}

fn extract_prefixed_blocking_path(path: &Path, prefix: &str, dest: &Path) -> Result<Vec<PathBuf>> {
    let mut file = File::open(path)?;
    let normalized_prefix = PathBuf::from(prefix.trim_matches('/'));
    extract_entries_blocking(&mut file, dest, &mut |relative_path| {
        let Ok(stripped) = relative_path.strip_prefix(&normalized_prefix) else {
            return None;
        };
        if stripped.as_os_str().is_empty() {
            return None;
        }
        Some(stripped.to_path_buf())
    })
}

fn by_name_bytes_path(path: &Path, name: &str) -> Result<Vec<u8>> {
    let mut file = File::open(path)?;
    read_archive_entry_bytes(&mut file, name)
}

fn read_archive_entry_bytes(reader: &mut dyn ReadSeek, name: &str) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(reader)?;
    read_entry_bytes(&mut archive, name)
}

fn read_entry_bytes(archive: &mut ZipArchive<&mut dyn ReadSeek>, name: &str) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    archive.by_name(name)?.read_to_end(&mut data)?;
    Ok(data)
}

fn extract_entries_blocking(
    reader: &mut dyn ReadSeek,
    dest: &Path,
    resolve_output_path: &mut dyn FnMut(&Path) -> Option<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let mut archive = ZipArchive::new(reader)?;
    extract_archive_entries(&mut archive, dest, resolve_output_path)
}

fn extract_archive_entries(
    archive: &mut ZipArchive<&mut dyn ReadSeek>,
    dest: &Path,
    resolve_output_path: &mut dyn FnMut(&Path) -> Option<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let mut extracted = Vec::new();

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(relative_path) = entry.enclosed_name() else {
            continue;
        };
        let Some(output_relative_path) = resolve_output_path(&relative_path) else {
            continue;
        };
        let output_path = dest.join(&output_relative_path);

        if entry.is_dir() {
            create_dir_all(&output_path)?;
            continue;
        }

        if let Some(parent) = output_path.parent() {
            create_dir_all(parent)?;
        }

        if entry.is_symlink() {
            extract_symlink_entry(&mut entry, dest, &output_path)?;
            extracted.push(output_path);
            continue;
        }

        let mut output = File::create(&output_path)?;
        io::copy(&mut entry, &mut output)?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            std::fs::set_permissions(&output_path, std::fs::Permissions::from_mode(mode & 0o777))?;
        }
        extracted.push(output_path);
    }

    Ok(extracted)
}

#[cfg(unix)]
fn extract_symlink_entry(entry: &mut dyn Read, dest: &Path, output_path: &Path) -> Result<()> {
    let mut target_bytes = Vec::new();
    entry.read_to_end(&mut target_bytes)?;
    let target = OsString::from_vec(target_bytes);
    let target_path = PathBuf::from(&target);
    let resolved = if target_path.is_absolute() {
        target_path.clone()
    } else {
        output_path.parent().unwrap_or(dest).join(&target_path)
    };
    let resolved = normalize_lexically(&resolved);
    let destination = normalize_lexically(dest);
    if !resolved.starts_with(&destination) {
        return Err(crate::error::Error::ZipSymlinkEscapesDestination {
            entry: output_path.to_string_lossy().to_string(),
            target: target.to_string_lossy().to_string(),
        });
    }

    if output_path.symlink_metadata().is_err() {
        std::os::unix::fs::symlink(&target, output_path)?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn extract_symlink_entry(_entry: &mut dyn Read, _dest: &Path, _output_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn normalize_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    normalized
}
