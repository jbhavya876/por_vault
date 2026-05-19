use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use pbkdf2::pbkdf2_hmac;
use rand::{RngCore, thread_rng};
use sha2::Sha256;
use std::str;

// Standard PBKDF2 iterations. High enough to slow down brute force, low enough that the CLI doesn't hang for 10 seconds.
const PBKDF2_ITERATIONS: u32 = 100_000;

/// Encrypts a plaintext secret key using a user-provided password.
/// Returns a hex string containing: [salt (16 bytes) | nonce (12 bytes) | ciphertext]
pub fn encrypt_key(plaintext_hex: &str, password: &str) -> String {
    let mut rng = thread_rng();

    // 1. Generate a random 16-byte salt
    let mut salt = [0u8; 16];
    rng.fill_bytes(&mut salt);

    // 2. Derive a 32-byte AES key from the password + salt
    let mut derived_key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(
        password.as_bytes(),
        &salt,
        PBKDF2_ITERATIONS,
        &mut derived_key,
    );
    let key = Key::<Aes256Gcm>::from_slice(&derived_key);

    // 3. Generate a random 12-byte nonce for AES-GCM
    let mut nonce_bytes = [0u8; 12];
    rng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    // 4. Encrypt the data
    let cipher = Aes256Gcm::new(key);
    let ciphertext = cipher
        .encrypt(nonce, plaintext_hex.as_bytes())
        .expect("Encryption failed");

    // 5. Pack everything into a single byte array and encode to Hex
    let mut packed_data = Vec::new();
    packed_data.extend_from_slice(&salt);
    packed_data.extend_from_slice(&nonce_bytes);
    packed_data.extend_from_slice(&ciphertext);

    hex::encode(packed_data)
}

/// Decrypts the packed hex string back into the raw plaintext secret key.
pub fn decrypt_key(packed_hex: &str, password: &str) -> Result<String, String> {
    let packed_data = hex::decode(packed_hex).map_err(|_| "Invalid hex format")?;

    // Verify the data is long enough (16 salt + 12 nonce + at least 1 byte ciphertext/tag)
    if packed_data.len() < 29 {
        return Err("Encrypted payload is too short".into());
    }

    // 1. Unpack the payload
    let salt = &packed_data[0..16];
    let nonce_bytes = &packed_data[16..28];
    let ciphertext = &packed_data[28..];

    // 2. Re-derive the exact same AES key using the extracted salt
    let mut derived_key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(
        password.as_bytes(),
        salt,
        PBKDF2_ITERATIONS,
        &mut derived_key,
    );
    let key = Key::<Aes256Gcm>::from_slice(&derived_key);
    let nonce = Nonce::from_slice(nonce_bytes);

    // 3. Decrypt the data (This will fail if the password is wrong!)
    let cipher = Aes256Gcm::new(key);
    let plaintext_bytes = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| "Decryption failed: Incorrect password or corrupted data")?;

    String::from_utf8(plaintext_bytes).map_err(|_| "Failed to parse decrypted key".into())
}
