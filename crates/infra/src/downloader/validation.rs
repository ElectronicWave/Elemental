use std::{io::Read, path::Path};

use sha1::{Digest, Sha1};

use super::task::{DownloadTask, validate_sha1};
use crate::error::{Error, Result};

const VALIDATION_BUFFER_SIZE: usize = 64 * 1024;

#[derive(Clone)]
pub struct StreamingValidator {
    validation: DownloadValidation,
    actual_size: u64,
    sha1: Option<Sha1>,
}

impl StreamingValidator {
    pub fn new(validation: DownloadValidation) -> Self {
        let sha1 = validation.expected_sha1.as_ref().map(|_| Sha1::new());
        Self {
            validation,
            actual_size: 0,
            sha1,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.actual_size += data.len() as u64;
        if let Some(sha1) = &mut self.sha1 {
            sha1.update(data);
        }
    }

    pub fn finish(self, path: &Path) -> Result<()> {
        if let Some(expected_size) = self.validation.expected_size
            && self.actual_size != expected_size
        {
            return Err(Error::SizeMismatch {
                path: path.to_path_buf(),
                expected: expected_size,
                actual: self.actual_size,
            });
        }

        if let Some(expected_sha1) = self.validation.expected_sha1 {
            validate_sha1(&expected_sha1)?;
            let actual_sha1 = hex::encode(self.sha1.unwrap_or_default().finalize());
            if actual_sha1 != expected_sha1.to_ascii_lowercase() {
                return Err(Error::Sha1Mismatch {
                    path: path.to_path_buf(),
                    expected: expected_sha1,
                    actual: actual_sha1,
                });
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DownloadValidation {
    pub expected_size: Option<u64>,
    pub expected_sha1: Option<String>,
}

impl DownloadValidation {
    pub fn from_task(task: &DownloadTask) -> Self {
        Self {
            expected_size: task.expected_size,
            expected_sha1: task.sha1.clone(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.expected_size.is_some() || self.expected_sha1.is_some()
    }

    pub fn streaming(&self) -> StreamingValidator {
        StreamingValidator::new(self.clone())
    }

    pub async fn matches(&self, path: &Path) -> Result<bool> {
        if !self.is_enabled() {
            return Ok(false);
        }

        let validation = self.clone();
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || validation.matches_blocking(&path)).await?
    }

    fn validate_file_blocking(&self, path: &Path) -> Result<()> {
        if !self.is_enabled() {
            return Ok(());
        }

        let mut file = std::fs::File::open(path)?;
        let mut validator = self.streaming();
        let mut buffer = [0u8; VALIDATION_BUFFER_SIZE];

        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }

            validator.update(&buffer[..read]);
        }

        validator.finish(path)
    }

    fn matches_blocking(&self, path: &Path) -> Result<bool> {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };

        if let Some(expected_size) = self.expected_size
            && metadata.len() != expected_size
        {
            return Ok(false);
        }

        if self.expected_sha1.is_none() {
            return Ok(true);
        }

        match self.validate_file_blocking(path) {
            Ok(()) => Ok(true),
            Err(Error::SizeMismatch { .. } | Error::Sha1Mismatch { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }
}
