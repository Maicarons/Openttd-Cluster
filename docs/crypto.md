# Authentication and Encryption

OTC's join security reuses OpenTTD/JGRPP's network crypto so ordinary clients
can connect. The implementation in `otc-crypto` is aligned with OpenTTD
`network_crypto.cpp` and is built on **monocypher 4.0.2**
(X25519 + BLAKE2b + XChaCha20-Poly1305).

## Constants

| Name                | Size (bytes) |
|---------------------|--------------|
| X25519 key / shared | 32           |
| X25519 nonce (kex & session) | 24   |
| AEAD MAC            | 16           |
| KEX proof message   | 8            |

## Authentication methods

| Method                | Value |
|-----------------------|-------|
| X25519KeyExchangeOnly | 0     |
| X25519Pake            | 1     |
| X25519AuthorizedKey   | 2     |

`KeyExchangeOnly` derives keys from the X25519 exchange alone (no password).
`Pake` folds the join password into the key derivation as the `extra` payload, so
a wrong password yields a different key and the proof fails. `AuthorizedKey` is
reserved for key-based auth.

## Handshake

```
S->C  ServerAuthenticationRequest
        method: u8
        server_pubkey: 32
        kex_nonce: 24
C->S  ClientAuthenticationResponse
        client_pubkey: 32
        mac: 16
        msg: 8            (8 random bytes)
S->C  ServerEnableEncryption
        encryption_nonce: 24
```

1. The server generates an X25519 keypair plus a `kex_nonce` (24) and an
   `encryption_nonce` (24), then sends `method + server_pubkey + kex_nonce`.
2. Both sides run X25519 to get a shared secret, then derive two 32-byte keys
   with BLAKE2b:

   ```
   shared   = X25519(my_secret, peer_pub)        # reject if all-zero (low-order point)
   digest   = BLAKE2b-64( shared
                        || server_pubkey
                        || client_pubkey
                        || extra )                # extra = password for PAKE, else ""
   c2s      = digest[0..32]     # client->server key
   s2c      = digest[32..64]    # server->client key
   ```

   The `server_pubkey || client_pubkey` order is fixed for both roles, so both
   ends compute identical `c2s` / `s2c`.
3. The client seals an 8-byte random `msg` with `crypto_aead_lock`
   (XChaCha20-Poly1305): key = `c2s`, nonce = `kex_nonce`,
   associated data = `client_pubkey`. It sends `client_pubkey + mac(16) +
   cipher(8)`. The server opens it with the same key/nonce/AD; success proves
   the client holds the matching secret. With PAKE, a wrong password makes the
   derived `c2s` differ and the open fails.
4. The server replies with `ServerEnableEncryption` carrying `encryption_nonce`.

## Session encryption

After `ServerEnableEncryption`, every game packet is sealed instead of sent in
the clear:

```
[ u16 size ] [ mac 16 ] [ type+payload ... ]
```

- The body `type+payload` (no size) is encrypted/decrypted with
  `crypto_aead_write` / `crypto_aead_read` (incremental XChaCha20-Poly1305),
  using `encryption_nonce`.
- Client→server uses key `c2s`; server→client uses key `s2c`.
- `size` covers the whole frame (size + mac + ciphertext); `mac` is 16 bytes;
  the remaining bytes are ciphertext.

The helpers `seal_packet` / `open_packet` in `otc-crypto` implement exactly this
layout.

## Implementation notes

- All secret material (`X25519KeyPair`, `DerivedKeys`, `SessionCipher` context)
  is zeroized on drop via `crypto_wipe`.
- The standalone MVP may skip the real handshake for `--smoke` / local runs; when
  it does, the auth / encryption packets carry placeholder (empty) payloads. The
  production path uses the full flow above.

## References

- Crate: `otc-crypto`.
- Upstream: `refs/OpenTTD/src/network/network_crypto.cpp`.
