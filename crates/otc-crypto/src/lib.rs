//! Crypto aligned with OpenTTD `network_crypto.cpp` + monocypher 4.0.2.
//!
//! Authentication (KeyExchangeOnly / PAKE / AuthorizedKey):
//! 1. Server sends method + server pubkey(32) + kex_nonce(24)
//! 2. Both derive keys via X25519 + BLAKE2b(shared || server_pub || client_pub || extra)
//! 3. Client encrypts 8-byte random message with crypto_aead_lock (XChaCha20-Poly1305)
//!    key=c2s, nonce=kex_nonce, ad=client_pub → sends client_pub(32)+mac(16)+msg(8)
//! 4. Server validates with crypto_aead_unlock
//! 5. ServerEnableEncryption carries encryption_nonce(24)
//! 6. Session packets: [u16 size][mac 16][type+payload] via crypto_aead_write/read

mod mono {
    use std::os::raw::{c_int, c_void};

    #[repr(C)]
    pub struct CryptoAeadCtx {
        pub counter: u64,
        pub key: [u8; 32],
        pub nonce: [u8; 8],
    }

    // Opaque BLAKE2b context (layout matches monocypher 4.0.2 on 64-bit).
    #[repr(C)]
    pub struct CryptoBlake2bCtx {
        hash: [u64; 8],
        input_offset: [u64; 2],
        input: [u64; 16],
        input_idx: usize,
        hash_size: usize,
    }

    extern "C" {
        pub fn crypto_wipe(secret: *mut c_void, size: usize);
        pub fn crypto_x25519_public_key(public_key: *mut u8, secret_key: *const u8);
        pub fn crypto_x25519(
            raw_shared_secret: *mut u8,
            your_secret_key: *const u8,
            their_public_key: *const u8,
        );
        pub fn crypto_blake2b_init(ctx: *mut CryptoBlake2bCtx, hash_size: usize);
        pub fn crypto_blake2b_update(
            ctx: *mut CryptoBlake2bCtx,
            message: *const u8,
            message_size: usize,
        );
        pub fn crypto_blake2b_final(ctx: *mut CryptoBlake2bCtx, hash: *mut u8);
        pub fn crypto_aead_lock(
            cipher_text: *mut u8,
            mac: *mut u8,
            key: *const u8,
            nonce: *const u8,
            ad: *const u8,
            ad_size: usize,
            plain_text: *const u8,
            text_size: usize,
        );
        pub fn crypto_aead_unlock(
            plain_text: *mut u8,
            mac: *const u8,
            key: *const u8,
            nonce: *const u8,
            ad: *const u8,
            ad_size: usize,
            cipher_text: *const u8,
            text_size: usize,
        ) -> c_int;
        pub fn crypto_aead_init_x(ctx: *mut CryptoAeadCtx, key: *const u8, nonce: *const u8);
        pub fn crypto_aead_write(
            ctx: *mut CryptoAeadCtx,
            cipher_text: *mut u8,
            mac: *mut u8,
            ad: *const u8,
            ad_size: usize,
            plain_text: *const u8,
            text_size: usize,
        );
        pub fn crypto_aead_read(
            ctx: *mut CryptoAeadCtx,
            plain_text: *mut u8,
            mac: *const u8,
            ad: *const u8,
            ad_size: usize,
            cipher_text: *const u8,
            text_size: usize,
        ) -> c_int;
    }

    pub fn wipe(buf: &mut [u8]) {
        unsafe { crypto_wipe(buf.as_mut_ptr() as *mut c_void, buf.len()) }
    }
}

use mono::{CryptoAeadCtx, CryptoBlake2bCtx};
use rand::rngs::OsRng;
use rand::RngCore;
use thiserror::Error;

pub const X25519_KEY_SIZE: usize = 32;
pub const X25519_NONCE_SIZE: usize = 24;
pub const X25519_MAC_SIZE: usize = 16;
pub const X25519_KEX_MSG_SIZE: usize = 8;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("authentication failed")]
    AuthFailed,
    #[error("invalid key material")]
    InvalidKey,
    #[error("invalid ciphertext / MAC")]
    DecryptFailed,
    #[error("invalid packet size for crypto")]
    InvalidSize,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkAuthenticationMethod {
    X25519KeyExchangeOnly = 0,
    X25519Pake = 1,
    X25519AuthorizedKey = 2,
}

impl NetworkAuthenticationMethod {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::X25519KeyExchangeOnly),
            1 => Some(Self::X25519Pake),
            2 => Some(Self::X25519AuthorizedKey),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PasswordGate {
    pub require_password: bool,
    pub password: String,
}

impl PasswordGate {
    pub fn with_password(password: impl Into<String>) -> Self {
        Self {
            require_password: true,
            password: password.into(),
        }
    }
    pub fn check(&self, provided: &str) -> Result<(), CryptoError> {
        if !self.require_password || provided == self.password {
            Ok(())
        } else {
            Err(CryptoError::AuthFailed)
        }
    }
}

#[derive(Clone)]
pub struct X25519KeyPair {
    secret: [u8; X25519_KEY_SIZE],
    public: [u8; X25519_KEY_SIZE],
}

impl X25519KeyPair {
    pub fn generate() -> Self {
        let mut secret = [0u8; X25519_KEY_SIZE];
        OsRng.fill_bytes(&mut secret);
        // monocypher clamps inside crypto_x25519; still generate random 32 bytes
        let mut public = [0u8; X25519_KEY_SIZE];
        unsafe { mono::crypto_x25519_public_key(public.as_mut_ptr(), secret.as_ptr()) };
        Self { secret, public }
    }

    pub fn from_secret(secret: [u8; X25519_KEY_SIZE]) -> Self {
        let mut public = [0u8; X25519_KEY_SIZE];
        unsafe { mono::crypto_x25519_public_key(public.as_mut_ptr(), secret.as_ptr()) };
        Self { secret, public }
    }

    pub fn public_key(&self) -> [u8; X25519_KEY_SIZE] {
        self.public
    }

    pub fn secret_key(&self) -> [u8; X25519_KEY_SIZE] {
        self.secret
    }
}

impl Drop for X25519KeyPair {
    fn drop(&mut self) {
        mono::wipe(&mut self.secret);
    }
}

#[derive(Debug, Clone)]
pub struct DerivedKeys {
    pub c2s: [u8; X25519_KEY_SIZE],
    pub s2c: [u8; X25519_KEY_SIZE],
}

impl Drop for DerivedKeys {
    fn drop(&mut self) {
        mono::wipe(&mut self.c2s);
        mono::wipe(&mut self.s2c);
    }
}

/// BLAKE2b-64 key derivation matching OpenTTD `X25519DerivedKeys::Exchange`.
pub fn derive_keys(
    our_secret: &[u8; X25519_KEY_SIZE],
    our_public: &[u8; X25519_KEY_SIZE],
    peer_public: &[u8; X25519_KEY_SIZE],
    we_are_server: bool,
    extra_payload: &str,
) -> Result<DerivedKeys, CryptoError> {
    let mut shared = [0u8; 32];
    unsafe {
        mono::crypto_x25519(
            shared.as_mut_ptr(),
            our_secret.as_ptr(),
            peer_public.as_ptr(),
        );
    }
    // Reject all-zero shared secret (low-order public key)
    if shared.iter().all(|&b| b == 0) {
        mono::wipe(&mut shared);
        return Err(CryptoError::InvalidKey);
    }

    let mut ctx = unsafe { std::mem::zeroed::<CryptoBlake2bCtx>() };
    let mut keys = [0u8; 64];
    unsafe {
        mono::crypto_blake2b_init(&mut ctx, 64);
        mono::crypto_blake2b_update(&mut ctx, shared.as_ptr(), shared.len());
        if we_are_server {
            mono::crypto_blake2b_update(&mut ctx, our_public.as_ptr(), our_public.len());
            mono::crypto_blake2b_update(&mut ctx, peer_public.as_ptr(), peer_public.len());
        } else {
            mono::crypto_blake2b_update(&mut ctx, peer_public.as_ptr(), peer_public.len());
            mono::crypto_blake2b_update(&mut ctx, our_public.as_ptr(), our_public.len());
        }
        mono::crypto_blake2b_update(&mut ctx, extra_payload.as_ptr(), extra_payload.len());
        mono::crypto_blake2b_final(&mut ctx, keys.as_mut_ptr());
    }
    mono::wipe(&mut shared);

    let mut c2s = [0u8; 32];
    let mut s2c = [0u8; 32];
    c2s.copy_from_slice(&keys[..32]);
    s2c.copy_from_slice(&keys[32..64]);
    mono::wipe(&mut keys);
    Ok(DerivedKeys { c2s, s2c })
}

/// One-shot AEAD lock used for authentication response (crypto_aead_lock).
pub fn aead_lock(
    key: &[u8; 32],
    nonce: &[u8; 24],
    ad: &[u8],
    plaintext: &[u8],
) -> ([u8; X25519_MAC_SIZE], Vec<u8>) {
    let mut cipher = vec![0u8; plaintext.len()];
    let mut mac = [0u8; X25519_MAC_SIZE];
    unsafe {
        mono::crypto_aead_lock(
            cipher.as_mut_ptr(),
            mac.as_mut_ptr(),
            key.as_ptr(),
            nonce.as_ptr(),
            ad.as_ptr(),
            ad.len(),
            plaintext.as_ptr(),
            plaintext.len(),
        );
    }
    (mac, cipher)
}

pub fn aead_unlock(
    key: &[u8; 32],
    nonce: &[u8; 24],
    ad: &[u8],
    mac: &[u8; X25519_MAC_SIZE],
    ciphertext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let mut plain = vec![0u8; ciphertext.len()];
    let rc = unsafe {
        mono::crypto_aead_unlock(
            plain.as_mut_ptr(),
            mac.as_ptr(),
            key.as_ptr(),
            nonce.as_ptr(),
            ad.as_ptr(),
            ad.len(),
            ciphertext.as_ptr(),
            ciphertext.len(),
        )
    };
    if rc != 0 {
        return Err(CryptoError::DecryptFailed);
    }
    Ok(plain)
}

/// Incremental session cipher (crypto_aead_init_x + write/read).
pub struct SessionCipher {
    ctx: CryptoAeadCtx,
}

impl SessionCipher {
    pub fn new(key: &[u8; 32], nonce: &[u8; 24]) -> Self {
        let mut ctx = unsafe { std::mem::zeroed::<CryptoAeadCtx>() };
        unsafe { mono::crypto_aead_init_x(&mut ctx, key.as_ptr(), nonce.as_ptr()) };
        Self { ctx }
    }

    pub fn encrypt(&mut self, plaintext: &[u8]) -> ([u8; X25519_MAC_SIZE], Vec<u8>) {
        let mut cipher = vec![0u8; plaintext.len()];
        let mut mac = [0u8; X25519_MAC_SIZE];
        unsafe {
            mono::crypto_aead_write(
                &mut self.ctx,
                cipher.as_mut_ptr(),
                mac.as_mut_ptr(),
                std::ptr::null(),
                0,
                plaintext.as_ptr(),
                plaintext.len(),
            );
        }
        (mac, cipher)
    }

    pub fn decrypt(
        &mut self,
        mac: &[u8; X25519_MAC_SIZE],
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        let mut plain = vec![0u8; ciphertext.len()];
        let rc = unsafe {
            mono::crypto_aead_read(
                &mut self.ctx,
                plain.as_mut_ptr(),
                mac.as_ptr(),
                std::ptr::null(),
                0,
                ciphertext.as_ptr(),
                ciphertext.len(),
            )
        };
        if rc != 0 {
            return Err(CryptoError::DecryptFailed);
        }
        Ok(plain)
    }
}

impl Drop for SessionCipher {
    fn drop(&mut self) {
        unsafe {
            mono::crypto_wipe(
                &mut self.ctx as *mut _ as *mut std::os::raw::c_void,
                std::mem::size_of::<CryptoAeadCtx>(),
            );
        }
    }
}

/// Server authentication state machine (OpenTTD CombinedAuthenticationServerHandler subset).
#[derive(Clone)]
pub struct ServerAuthState {
    keys: X25519KeyPair,
    pub key_exchange_nonce: [u8; X25519_NONCE_SIZE],
    pub encryption_nonce: [u8; X25519_NONCE_SIZE],
    pub method: NetworkAuthenticationMethod,
    /// Password used as extra_payload for PAKE; empty for KeyExchangeOnly.
    pub password: String,
    derived: Option<DerivedKeys>,
    peer_public: Option<[u8; X25519_KEY_SIZE]>,
}

impl ServerAuthState {
    pub fn generate(method: NetworkAuthenticationMethod) -> Self {
        Self::generate_with_password(method, "")
    }

    pub fn generate_with_password(
        method: NetworkAuthenticationMethod,
        password: impl Into<String>,
    ) -> Self {
        let mut key_exchange_nonce = [0u8; X25519_NONCE_SIZE];
        let mut encryption_nonce = [0u8; X25519_NONCE_SIZE];
        OsRng.fill_bytes(&mut key_exchange_nonce);
        OsRng.fill_bytes(&mut encryption_nonce);
        Self {
            keys: X25519KeyPair::generate(),
            key_exchange_nonce,
            encryption_nonce,
            method,
            password: password.into(),
            derived: None,
            peer_public: None,
        }
    }

    pub fn public_key_bytes(&self) -> [u8; X25519_KEY_SIZE] {
        self.keys.public_key()
    }

    /// Wire: method(u8) + pubkey(32) + kex_nonce(24)
    pub fn build_request_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + X25519_KEY_SIZE + X25519_NONCE_SIZE);
        out.push(self.method as u8);
        out.extend_from_slice(&self.keys.public_key());
        out.extend_from_slice(&self.key_exchange_nonce);
        out
    }

    pub fn extra_payload(&self) -> &str {
        match self.method {
            NetworkAuthenticationMethod::X25519Pake => self.password.as_str(),
            _ => "",
        }
    }

    /// Process ClientAuthenticationResponse body: pubkey(32)+mac(16)+msg(8)
    pub fn receive_response(&mut self, body: &[u8]) -> Result<(), CryptoError> {
        if body.len() != X25519_KEY_SIZE + X25519_MAC_SIZE + X25519_KEX_MSG_SIZE {
            return Err(CryptoError::InvalidSize);
        }
        let mut peer = [0u8; X25519_KEY_SIZE];
        peer.copy_from_slice(&body[..32]);
        let mut mac = [0u8; X25519_MAC_SIZE];
        mac.copy_from_slice(&body[32..48]);
        let cipher = &body[48..56];

        let derived = derive_keys(
            &self.keys.secret_key(),
            &self.keys.public_key(),
            &peer,
            true,
            self.extra_payload(),
        )?;
        aead_unlock(&derived.c2s, &self.key_exchange_nonce, &peer, &mac, cipher)?;
        self.peer_public = Some(peer);
        self.derived = Some(derived);
        Ok(())
    }

    pub fn build_enable_encryption_payload(&self) -> Vec<u8> {
        self.encryption_nonce.to_vec()
    }

    pub fn create_session_ciphers(&self) -> Result<(SessionCipher, SessionCipher), CryptoError> {
        let d = self.derived.as_ref().ok_or(CryptoError::AuthFailed)?;
        // Server send = s2c, server receive = c2s
        Ok((
            SessionCipher::new(&d.s2c, &self.encryption_nonce),
            SessionCipher::new(&d.c2s, &self.encryption_nonce),
        ))
    }
}

/// Client-side helper for tests and future admin clients.
pub struct ClientAuthState {
    keys: X25519KeyPair,
    peer_public: [u8; X25519_KEY_SIZE],
    key_exchange_nonce: [u8; X25519_NONCE_SIZE],
    encryption_nonce: [u8; X25519_NONCE_SIZE],
    method: NetworkAuthenticationMethod,
    password: String,
    derived: Option<DerivedKeys>,
}

impl ClientAuthState {
    pub fn receive_request(payload: &[u8], password: &str) -> Result<Self, CryptoError> {
        if payload.len() < 1 + X25519_KEY_SIZE + X25519_NONCE_SIZE {
            return Err(CryptoError::InvalidSize);
        }
        let method =
            NetworkAuthenticationMethod::from_u8(payload[0]).ok_or(CryptoError::InvalidKey)?;
        let mut peer = [0u8; 32];
        peer.copy_from_slice(&payload[1..33]);
        let mut nonce = [0u8; 24];
        nonce.copy_from_slice(&payload[33..57]);
        Ok(Self {
            keys: X25519KeyPair::generate(),
            peer_public: peer,
            key_exchange_nonce: nonce,
            encryption_nonce: [0u8; 24],
            method,
            password: password.into(),
            derived: None,
        })
    }

    fn extra(&self) -> &str {
        match self.method {
            NetworkAuthenticationMethod::X25519Pake => self.password.as_str(),
            _ => "",
        }
    }

    /// Body only (no packet type): pubkey+mac+msg
    pub fn build_response_body(&mut self) -> Result<Vec<u8>, CryptoError> {
        let derived = derive_keys(
            &self.keys.secret_key(),
            &self.keys.public_key(),
            &self.peer_public,
            false,
            self.extra(),
        )?;
        let mut message = [0u8; X25519_KEX_MSG_SIZE];
        OsRng.fill_bytes(&mut message);
        let (mac, cipher) = aead_lock(
            &derived.c2s,
            &self.key_exchange_nonce,
            &self.keys.public_key(),
            &message,
        );
        self.derived = Some(derived);
        let mut out = Vec::with_capacity(32 + 16 + 8);
        out.extend_from_slice(&self.keys.public_key());
        out.extend_from_slice(&mac);
        out.extend_from_slice(&cipher);
        Ok(out)
    }

    pub fn receive_enable_encryption(&mut self, nonce: &[u8]) -> Result<(), CryptoError> {
        if nonce.len() != X25519_NONCE_SIZE {
            return Err(CryptoError::InvalidSize);
        }
        self.encryption_nonce.copy_from_slice(nonce);
        Ok(())
    }

    pub fn create_session_ciphers(&self) -> Result<(SessionCipher, SessionCipher), CryptoError> {
        let d = self.derived.as_ref().ok_or(CryptoError::AuthFailed)?;
        // Client send = c2s, client receive = s2c
        Ok((
            SessionCipher::new(&d.c2s, &self.encryption_nonce),
            SessionCipher::new(&d.s2c, &self.encryption_nonce),
        ))
    }
}

/// Encrypt a full game packet buffer that already has size placeholder + payload starting at offset 2.
/// Layout after: [size_lo][size_hi][mac 16][type+payload...]
pub fn seal_packet(send: &mut SessionCipher, type_and_payload: &[u8]) -> Vec<u8> {
    let (mac, cipher) = send.encrypt(type_and_payload);
    let total = 2 + X25519_MAC_SIZE + cipher.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&(total as u16).to_le_bytes());
    out.extend_from_slice(&mac);
    out.extend_from_slice(&cipher);
    out
}

/// Decrypt packet after size field has been stripped or with full packet including size.
/// Input: full wire packet including size.
pub fn open_packet(recv: &mut SessionCipher, full: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if full.len() < 2 + X25519_MAC_SIZE + 1 {
        return Err(CryptoError::InvalidSize);
    }
    let size = u16::from_le_bytes([full[0], full[1]]) as usize;
    if size != full.len() {
        return Err(CryptoError::InvalidSize);
    }
    let mut mac = [0u8; 16];
    mac.copy_from_slice(&full[2..18]);
    let cipher = &full[18..];
    recv.decrypt(&mac, cipher)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_payload_size() {
        let s = ServerAuthState::generate(NetworkAuthenticationMethod::X25519KeyExchangeOnly);
        let p = s.build_request_payload();
        assert_eq!(p.len(), 1 + 32 + 24);
        assert_eq!(p[0], 0);
    }

    #[test]
    fn key_exchange_only_roundtrip() {
        let mut server =
            ServerAuthState::generate(NetworkAuthenticationMethod::X25519KeyExchangeOnly);
        let req = server.build_request_payload();
        let mut client = ClientAuthState::receive_request(&req, "").unwrap();
        let body = client.build_response_body().unwrap();
        server.receive_response(&body).unwrap();
        client
            .receive_enable_encryption(&server.build_enable_encryption_payload())
            .unwrap();
        let (mut s_send, mut s_recv) = server.create_session_ciphers().unwrap();
        let (mut c_send, mut c_recv) = client.create_session_ciphers().unwrap();

        let msg = b"\x14hello-frame"; // pretend type + payload
        let wire = seal_packet(&mut s_send, msg);
        let plain = open_packet(&mut c_recv, &wire).unwrap();
        assert_eq!(plain, msg);

        let msg2 = b"\x02client-join";
        let wire2 = seal_packet(&mut c_send, msg2);
        let plain2 = open_packet(&mut s_recv, &wire2).unwrap();
        assert_eq!(plain2, msg2);
    }

    #[test]
    fn pake_wrong_password_fails() {
        let mut server = ServerAuthState::generate_with_password(
            NetworkAuthenticationMethod::X25519Pake,
            "secret",
        );
        let req = server.build_request_payload();
        let mut client = ClientAuthState::receive_request(&req, "wrong").unwrap();
        let body = client.build_response_body().unwrap();
        assert!(server.receive_response(&body).is_err());
    }

    #[test]
    fn pake_correct_password() {
        let mut server = ServerAuthState::generate_with_password(
            NetworkAuthenticationMethod::X25519Pake,
            "secret",
        );
        let req = server.build_request_payload();
        let mut client = ClientAuthState::receive_request(&req, "secret").unwrap();
        let body = client.build_response_body().unwrap();
        server.receive_response(&body).unwrap();
    }

    #[test]
    fn password_gate() {
        let g = PasswordGate::with_password("x");
        assert!(g.check("x").is_ok());
        assert!(g.check("y").is_err());
    }
}
