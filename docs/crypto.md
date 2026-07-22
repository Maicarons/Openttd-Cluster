# Network crypto (OpenTTD parity)

Source of truth: `refs/OpenTTD/src/network/network_crypto.cpp` + monocypher 4.0.2.

## Algorithms

| Step | OpenTTD / monocypher API | OTC |
|------|--------------------------|-----|
| Key exchange | `crypto_x25519` | monocypher FFI |
| KDF | `crypto_blake2b` 64 bytes: shared \|\| server_pub \|\| client_pub \|\| extra | same |
| Auth proof | `crypto_aead_lock` (XChaCha20-Poly1305, nonce=kex_nonce, ad=client_pub, msg=8 rand) | same |
| Session | `crypto_aead_init_x` + `write`/`read` (rekeying stream) | `SessionCipher` |
| Wire packet | `[u16 size][mac 16][type+payload]` size unencrypted | `seal_packet` / `open_packet` |

## Methods

- `X25519KeyExchangeOnly` (0) — no password extra
- `X25519Pake` (1) — password string as BLAKE2b extra_payload
- `X25519AuthorizedKey` (2) — same kex; ACL check staged (list not yet wired)

## Server flow

1. `ClientJoin` (clear)
2. `ServerAuthenticationRequest`: method + server_pub(32) + kex_nonce(24)
3. `ClientAuthenticationResponse`: client_pub(32) + mac(16) + msg(8)
4. `ServerEnableEncryption`: encryption_nonce(24) (clear)
5. All later packets encrypted

## Run crypto tests

```bash
cargo test -p otc-crypto
cargo test -p otc-game-server -- real_crypto
cargo run -p otc-standalone -- --strict-auth --game-port 3979
cargo run -p otc-bench --release -- --crypto --clients 8
```

Note: plan.md historically said "XSalsa20"; upstream OpenTTD 16 uses monocypher **XChaCha20-Poly1305** (`crypto_aead_init_x`).
