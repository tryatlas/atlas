//! The OS keychain behind agent variables marked sensitive in Settings →
//! Agents. The installed map keeps only a sensitive variable's name; its value
//! is written here, read back only when the agent starts
//! ([`atlas_agent_store::SecretEnv`]), and never sent to the webview.
//!
//! The legacy item is service [`SERVICE`], account `<agent id>/<NAME>`.
//! Windows values use a committed manifest and bounded binary chunks, because
//! Credential Manager limits each blob to 2560 bytes.

use atlas_agent_store::SecretSource;

const SERVICE: &str = "Atlas agent variables";

#[cfg(any(windows, test))]
mod chunked;

static TRANSACTION: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// Install the platform credential store as keyring-core's process-wide
/// default, if no store is installed yet. Idempotent and cheap once installed.
///
/// keyring-core has no store until one is set, and every `Entry::new` before
/// that fails with `NoDefaultStore`. Every entry Atlas makes goes through here
/// first, so there is no start-up ordering to get wrong. A store a caller
/// already installed (the tests install mocks) is left alone. A failure to
/// build the store is returned, not cached: the next call tries again.
///
/// Each platform's store reads and writes the OS items keyring 3 did:
///
/// - macOS: the login keychain, a generic password.
/// - Windows: a Credential Manager generic credential, target `user.service`.
/// - Linux: Secret Service items with attributes `service` and `username`, in
///   the default collection.
fn ensure_credential_store() -> keyring_core::Result<()> {
    static INSTALL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    if keyring_core::get_default_store().is_some() {
        return Ok(());
    }
    let _guard = INSTALL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if keyring_core::get_default_store().is_some() {
        return Ok(());
    }
    keyring_core::set_default_store(platform_store()?);
    Ok(())
}

#[cfg(target_os = "macos")]
fn platform_store() -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "windows")]
fn platform_store() -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(target_os = "linux")]
fn platform_store() -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn platform_store() -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
    Err(keyring_core::Error::NotSupportedByStore(
        "no credential store for this platform".to_string(),
    ))
}

fn entry(agent: &str, name: &str) -> keyring_core::Result<keyring_core::Entry> {
    ensure_credential_store()?;
    keyring_core::Entry::new(SERVICE, &format!("{agent}/{name}"))
}

/// The store's view of the keychain.
pub struct Keychain;

impl SecretSource for Keychain {
    fn read(&self, agent: &str, name: &str) -> Option<String> {
        let _guard = TRANSACTION.lock();
        #[cfg(windows)]
        match chunked::read(&WindowsChunks, &format!("{agent}/{name}")) {
            Ok(Some(value)) => return Some(value),
            Ok(None) => {}
            Err(e) => {
                tracing::warn!(target: "atlas::agents", agent, name, "couldn't read a sensitive variable: {e}");
                return None;
            }
        }
        match entry(agent, name).and_then(|e| e.get_password()) {
            Ok(value) => Some(value),
            Err(keyring_core::Error::NoEntry) => None,
            Err(e) => {
                tracing::warn!(
                    target: "atlas::agents",
                    agent, name, "couldn't read a sensitive variable from the keychain: {e}"
                );
                None
            }
        }
    }
}

/// Store a value. Blocking: call it from `spawn_blocking`.
pub fn write(agent: &str, name: &str, value: &str) -> Result<(), String> {
    let _guard = TRANSACTION.lock();
    #[cfg(windows)]
    {
        chunked::write(&WindowsChunks, &format!("{agent}/{name}"), value)?;
        // The new manifest is already durable. A leftover legacy value is
        // ignored by readers, and delete() also removes it.
        let _ = entry(agent, name).and_then(|e| e.delete_credential());
        Ok(())
    }
    #[cfg(not(windows))]
    entry(agent, name)
        .and_then(|e| e.set_password(value))
        .map_err(|e| format!("saving {name} to the keychain: {e}"))
}

/// Forget a value; one that was never stored is already forgotten.
/// Blocking: call it from `spawn_blocking`.
pub fn delete(agent: &str, name: &str) -> Result<(), String> {
    let _guard = TRANSACTION.lock();
    match entry(agent, name).and_then(|e| e.delete_credential()) {
        Ok(()) | Err(keyring_core::Error::NoEntry) => {
            #[cfg(windows)]
            chunked::delete(&WindowsChunks, &format!("{agent}/{name}"))?;
            Ok(())
        }
        Err(e) => Err(format!("removing {name} from the keychain: {e}")),
    }
}

#[cfg(windows)]
struct WindowsChunks;

#[cfg(windows)]
impl WindowsChunks {
    fn entry(account: &str) -> keyring_core::Result<keyring_core::Entry> {
        ensure_credential_store()?;
        keyring_core::Entry::new("Atlas agent variables chunks v1", account)
    }
}

#[cfg(windows)]
impl chunked::Store for WindowsChunks {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        match Self::entry(key).and_then(|e| e.get_secret()) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        Self::entry(key)
            .and_then(|e| e.set_secret(bytes))
            .map_err(|e| e.to_string())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        match Self::entry(key).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}
