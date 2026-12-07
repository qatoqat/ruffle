use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use ruffle_core::backend::storage::StorageBackend;
use web_sys::Storage;

pub struct LocalStorageBackend {
    storage: Storage,
    /// Put before every name.
    scope: String,
}

impl LocalStorageBackend {
    pub(crate) fn new(storage: Storage) -> Self {
        LocalStorageBackend {
            storage,
            scope: String::new(),
        }
    }

    /// Only for names that start with `scope`.
    #[cfg(feature = "glacier")]
    pub(crate) fn scoped(storage: Storage, scope: String) -> Self {
        LocalStorageBackend { storage, scope }
    }

    fn key(&self, name: &str) -> String {
        format!("{}{name}", self.scope)
    }
}

impl StorageBackend for LocalStorageBackend {
    fn get(&self, name: &str) -> Option<Vec<u8>> {
        if let Ok(Some(data)) = self.storage.get(&self.key(name))
            && let Ok(data) = BASE64_STANDARD.decode(data)
        {
            Some(data)
        } else {
            None
        }
    }

    fn put(&mut self, name: &str, value: &[u8]) -> bool {
        self.storage
            .set(&self.key(name), &BASE64_STANDARD.encode(value))
            .is_ok()
    }

    fn remove_key(&mut self, name: &str) {
        let _ = self.storage.delete(&self.key(name));
    }
}
