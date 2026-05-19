use bitcoin::PublicKey;
use secp256k1::{Secp256k1, SecretKey, rand::thread_rng}; 

/// A wrapper to hold our paired keys
pub struct VaultKeypair {
    pub secret: SecretKey,
    pub public: PublicKey, 
}

impl VaultKeypair {
    /// Generates a fresh, cryptographically secure keypair.
    pub fn generate() -> Self {
        let secp = Secp256k1::new();

        // 1. Generate the raw secp256k1 keypair
        let (secret, raw_public) = secp.generate_keypair(&mut thread_rng());

        // 2. Wrap the raw public key in Bitcoin's type.
        let public = PublicKey::new(raw_public);

        Self { secret, public }
    }
}
