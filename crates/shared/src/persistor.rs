use crate::{error::Result, scope::Scope, version::Persistor};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::{io::ErrorKind, marker::PhantomData, path::PathBuf, sync::Arc};
use tokio::fs::{read_to_string, write};
use tokio::sync::Mutex;

pub struct NoPersistor;

impl<V> Persistor<V> for NoPersistor {
    async fn load(&self) -> Result<Option<V>> {
        Ok(None)
    }

    async fn save(&self, _value: &V) -> Result<()> {
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct MemoryPersistor<V> {
    value: Arc<Mutex<Option<V>>>,
}

impl<V> MemoryPersistor<V> {
    pub fn new(value: Option<V>) -> Self {
        Self {
            value: Arc::new(Mutex::new(value)),
        }
    }
}

impl<V> Persistor<V> for MemoryPersistor<V>
where
    V: Clone,
{
    async fn load(&self) -> Result<Option<V>> {
        Ok(self.value.lock().await.clone())
    }

    async fn save(&self, value: &V) -> Result<()> {
        self.value.lock().await.replace(value.clone());
        Ok(())
    }
}

pub trait PersistorIO<S> {
    fn read(path: PathBuf) -> impl Future<Output = Result<Option<S>>>;
    fn write(path: PathBuf, data: S) -> impl Future<Output = Result<()>>;
}

pub struct AsyncFileStringIO;

impl PersistorIO<String> for AsyncFileStringIO {
    async fn read(path: PathBuf) -> Result<Option<String>> {
        match read_to_string(&path).await {
            Ok(d) => Ok(Some(d)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    async fn write(path: PathBuf, data: String) -> Result<()> {
        write(&path, data).await?;
        Ok(())
    }
}

pub struct CustomPersistor<
    V: Serialize + DeserializeOwned,
    S,
    D: ?Sized,
    IO: PersistorIO<S>,
    Ser: Fn(&V) -> Result<S>,
    De: Fn(&D) -> Result<V>,
> {
    pub ser: Ser,
    pub de: De,
    pub id: String,
    pub scope: Scope,
    pub suffix: Option<String>,
    _marker: CustomPersistorMarker<IO, V, S, D>,
}

#[allow(type_alias_bounds)]
type CustomPersistorMarker<IO, V, S, D: ?Sized> = PhantomData<(IO, V, S, fn(&D))>;

impl<V, S, D, IO, Ser, De> CustomPersistor<V, S, D, IO, Ser, De>
where
    V: Serialize + DeserializeOwned,
    D: ?Sized,
    IO: PersistorIO<S>,
    Ser: Fn(&V) -> Result<S>,
    De: Fn(&D) -> Result<V>,
    S: AsRef<D>,
{
    pub fn new(ser: Ser, de: De, id: String, scope: Scope, suffix: Option<String>) -> Self {
        Self {
            ser,
            de,
            id,
            scope,
            suffix,
            _marker: PhantomData,
        }
    }
}

#[cfg(feature = "json")]
pub type JsonFilePersistor<V> = CustomPersistor<
    V,
    String,
    str,
    AsyncFileStringIO,
    fn(&V) -> Result<String>,
    fn(&str) -> Result<V>,
>;

#[cfg(feature = "json")]
fn serialize_json<V: Serialize>(value: &V) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

#[cfg(feature = "json")]
fn deserialize_json<V: DeserializeOwned>(value: &str) -> Result<V> {
    Ok(serde_json::from_slice(value.as_bytes())?)
}

async fn resolve_and_read<S, IO: PersistorIO<S>>(
    scope: &Scope,
    id: &str,
    suffix: Option<String>,
) -> Result<Option<S>> {
    let path = scope.get_full_path(id, suffix).await?;
    IO::read(path).await
}

async fn resolve_and_write<S, IO: PersistorIO<S>>(
    scope: &Scope,
    id: &str,
    suffix: Option<String>,
    data: S,
) -> Result<()> {
    let path = scope.get_full_path(id, suffix).await?;
    IO::write(path, data).await
}

impl<V, S, D, IO, Ser, De> Persistor<V> for CustomPersistor<V, S, D, IO, Ser, De>
where
    V: Serialize + DeserializeOwned,
    D: ?Sized,
    IO: PersistorIO<S>,
    Ser: Fn(&V) -> Result<S>,
    De: Fn(&D) -> Result<V>,
    S: AsRef<D>,
{
    async fn load(&self) -> Result<Option<V>> {
        let data = resolve_and_read::<S, IO>(&self.scope, &self.id, self.suffix.clone()).await?;
        match data {
            Some(d) => Ok(Some((self.de)(d.as_ref())?)),
            None => Ok(None),
        }
    }

    async fn save(&self, value: &V) -> Result<()> {
        let data = (self.ser)(value)?;
        resolve_and_write::<S, IO>(&self.scope, &self.id, self.suffix.clone(), data).await
    }
}

#[cfg(feature = "json")]
pub fn json_persistor<V: Serialize + DeserializeOwned>(
    id: String,
    scope: Scope,
) -> JsonFilePersistor<V> {
    CustomPersistor::new(
        serialize_json::<V>,
        deserialize_json::<V>,
        id,
        scope,
        Some("json".to_string()),
    )
}

#[cfg(feature = "toml")]
pub type TomlFilePersistor<V> = CustomPersistor<
    V,
    String,
    str,
    AsyncFileStringIO,
    fn(&V) -> Result<String>,
    fn(&str) -> Result<V>,
>;

#[cfg(feature = "toml")]
fn serialize_toml<V: Serialize>(value: &V) -> Result<String> {
    Ok(toml::to_string(value)?)
}

#[cfg(feature = "toml")]
fn deserialize_toml<V: DeserializeOwned>(value: &str) -> Result<V> {
    Ok(toml::from_str(value)?)
}

#[cfg(feature = "toml")]
pub fn toml_persistor<V: Serialize + DeserializeOwned>(
    id: String,
    scope: Scope,
) -> TomlFilePersistor<V> {
    CustomPersistor::new(
        serialize_toml::<V>,
        deserialize_toml::<V>,
        id,
        scope,
        Some("toml".to_string()),
    )
}
