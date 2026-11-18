use super::{Error, Result, Secret};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
pub type Verifier = [u8; 32];
pub fn verifier(secret: &Secret) -> Verifier {
    let mut digest = Sha256::new();
    if secret.is_bridge() {
        digest.update(b"soda-native-bridge-v1\0");
    }
    digest.update(secret.expose().as_bytes());
    digest.finalize().into()
}
pub fn matches_verifier(secret: &Secret, expected: &Verifier) -> bool {
    bool::from(verifier(secret).ct_eq(expected))
}
pub fn random_secret() -> Result<Secret> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
    Ok(Secret::from_bytes(bytes))
}
