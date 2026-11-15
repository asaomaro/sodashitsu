use super::{Error, MAX_AUTH_INPUT_BYTES, Result, Secret};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio::{sync::Semaphore, task::JoinHandle};
#[derive(Clone)]
pub struct CryptoPool {
    slots: Arc<Semaphore>,
}
impl Default for CryptoPool {
    fn default() -> Self {
        Self::new()
    }
}
impl CryptoPool {
    pub fn new() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(2)),
        }
    }
    pub fn in_flight(&self) -> usize {
        2 - self.slots.available_permits()
    }
    /// Accepts a bounded owned job. Dropping its ticket does not release its permit early.
    pub fn derive(&self, password: Secret, salt: Vec<u8>) -> Result<Derivation> {
        self.derive_with(password, salt, || {})
    }
    fn derive_with(
        &self,
        password: Secret,
        salt: Vec<u8>,
        before: impl FnOnce() + Send + 'static,
    ) -> Result<Derivation> {
        if password.expose().len() > MAX_AUTH_INPUT_BYTES || salt.len() > super::MAX_AUTH_DATA_BYTES
        {
            return Err(Error::LimitExceeded);
        }
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| Error::NoRuntime)?;
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let task = runtime.spawn_blocking(move || {
            let _permit = permit;
            before();
            let params = scrypt::Params::new(14, 8, 1).map_err(|_| Error::Crypto)?;
            let mut output = [0; 32];
            scrypt::scrypt(password.expose().as_bytes(), &salt, &params, &mut output)
                .map_err(|_| Error::Crypto)?;
            Ok(DerivedKey(output))
        });
        Ok(Derivation(task))
    }
}
pub struct Derivation(JoinHandle<Result<DerivedKey>>);
impl Derivation {
    pub async fn wait(self) -> Result<DerivedKey> {
        self.0.await.map_err(|_| Error::Crypto)?
    }
}
pub struct DerivedKey([u8; 32]);
impl DerivedKey {
    pub fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}
impl std::fmt::Debug for DerivedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DerivedKey([redacted])")
    }
}
pub fn hex_string(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
    }
    out
}
/// Node Buffer.from(value, 'hex'): decode pairs until an incomplete/invalid pair.
pub fn hex_prefix(value: &str) -> Vec<u8> {
    fn digit(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().as_chunks::<2>().0 {
        let (Some(a), Some(b)) = (digit(pair[0]), digit(pair[1])) else {
            break;
        };
        out.push(a * 16 + b);
    }
    out
}
pub fn verify_derived(actual: &DerivedKey, expected: &Secret) -> bool {
    let expected = hex_prefix(expected.expose());
    expected.len() == 32 && bool::from(actual.expose().as_slice().ct_eq(&expected))
}
pub fn session_hash(id: &Secret) -> Secret {
    Secret::new(hex_string(&Sha256::digest(id.expose().as_bytes())))
}
pub fn random_secret() -> Result<Secret> {
    let mut bytes = [0; 24];
    getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
    Ok(Secret::new(URL_SAFE_NO_PAD.encode(bytes)))
}
pub fn random_salt() -> Result<Vec<u8>> {
    let mut bytes = vec![0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    #[tokio::test]
    async fn dropped_tickets_retain_blocking_capacity_until_jobs_finish() {
        let pool = CryptoPool::new();
        let gate = Arc::new(Barrier::new(3));
        for _ in 0..2 {
            let gate = gate.clone();
            drop(
                pool.derive_with(Secret::new("dummy-test".into()), vec![0; 16], move || {
                    gate.wait();
                })
                .unwrap(),
            );
        }
        assert_eq!(pool.in_flight(), 2);
        assert!(matches!(
            pool.derive(Secret::new("dummy".into()), vec![]),
            Err(Error::Busy)
        ));
        gate.wait();
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            while pool.in_flight() != 0 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }
}
