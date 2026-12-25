//! Defense in depth for the shared desktop vault. The Tauri single-instance
//! plugin handles ordinary relaunch/focus; this OS lock prevents any competing
//! desktop process from opening the same vault during simultaneous startup.
use std::{
    fs::{File, OpenOptions, TryLockError},
    io,
    path::Path,
};

pub(crate) struct VaultInstanceLock {
    _file: File,
}

impl VaultInstanceLock {
    pub(crate) fn acquire(data_dir: &Path) -> io::Result<Option<Self>> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(data_dir.join("desktop-instance.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VaultInstanceLock;

    #[test]
    fn one_vault_owner_and_relaunch_after_release() {
        let dir = tempfile::tempdir().unwrap();
        let first = VaultInstanceLock::acquire(dir.path()).unwrap().unwrap();
        assert!(VaultInstanceLock::acquire(dir.path()).unwrap().is_none());
        drop(first);
        assert!(VaultInstanceLock::acquire(dir.path()).unwrap().is_some());
    }
}
