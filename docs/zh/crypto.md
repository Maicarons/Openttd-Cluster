# 加密

OpenTTD 对照来源是 `refs/OpenTTD/src/network/network_crypto.cpp`，当前实现使用 vendored 的 `monocypher 4.0.2`。

## 关键步骤

- X25519 密钥交换
- BLAKE2b 派生
- XChaCha20-Poly1305 认证和会话加密

## 测试命令

```bash
cargo test -p otc-crypto
cargo test -p otc-game-server -- real_crypto
```

详细字段和顺序见英文版 [crypto](../crypto)。
