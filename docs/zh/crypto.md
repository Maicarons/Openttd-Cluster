# 认证与加密

OTC 的加入安全复用 OpenTTD/JGRPP 的网络加密，这样普通客户端也能连接。`otc-crypto`
里的实现与 OpenTTD `network_crypto.cpp` 对齐，并基于 **monocypher 4.0.2**
（X25519 + BLAKE2b + XChaCha20-Poly1305）。

## 常量

| 名称                | 大小（字节） |
|---------------------|--------------|
| X25519 密钥 / 共享密钥 | 32        |
| X25519 nonce（握手与会话） | 24      |
| AEAD MAC            | 16           |
| 握手证明消息         | 8            |

## 认证方式

| 方式                  | 值    |
|-----------------------|-------|
| X25519KeyExchangeOnly | 0     |
| X25519Pake            | 1     |
| X25519AuthorizedKey   | 2     |

`KeyExchangeOnly` 仅由 X25519 交换推导密钥（无密码）。`Pake` 把加入密码作为
`extra` 折进密钥推导，因此密码错误会得到不同的密钥，证明失败。`AuthorizedKey`
保留给基于密钥的认证。

## 握手流程

```
S->C  ServerAuthenticationRequest
        method: u8
        server_pubkey: 32
        kex_nonce: 24
C->S  ClientAuthenticationResponse
        client_pubkey: 32
        mac: 16
        msg: 8            (8 字节随机)
S->C  ServerEnableEncryption
        encryption_nonce: 24
```

1. 服务器生成 X25519 密钥对，以及 `kex_nonce` (24) 和 `encryption_nonce` (24)，
   然后发送 `method + server_pubkey + kex_nonce`。
2. 双方都做 X25519 得到共享密钥，再用 BLAKE2b 推导出两个 32 字节密钥：

   ```
   shared   = X25519(my_secret, peer_pub)        # 全零则拒绝（低阶点）
   digest   = BLAKE2b-64( shared
                        || server_pubkey
                        || client_pubkey
                        || extra )                # extra = PAKE 的密码，否则为 ""
   c2s      = digest[0..32]     # 客户端→服务器 密钥
   s2c      = digest[32..64]    # 服务器→客户端 密钥
   ```

   `server_pubkey || client_pubkey` 的顺序对双方都固定，因此两端算出的
   `c2s` / `s2c` 一致。
3. 客户端用 `crypto_aead_lock`（XChaCha20-Poly1305）密封 8 字节随机 `msg`：
   key = `c2s`，nonce = `kex_nonce`，关联数据 = `client_pubkey`。发送
   `client_pubkey + mac(16) + cipher(8)`。服务器用相同的 key/nonce/AD 解开；
   成功即证明客户端持有匹配的私钥。PAKE 下密码错误会使推导出的 `c2s` 不同，
   解不开。
4. 服务器回 `ServerEnableEncryption`，携带 `encryption_nonce`。

## 会话加密

`ServerEnableEncryption` 之后，每个游戏包都改为加密发送，而非明文：

```
[ u16 size ] [ mac 16 ] [ type+payload ... ]
```

- 主体 `type+payload`（不含 size）用 `crypto_aead_write` / `crypto_aead_read`
  （增量式 XChaCha20-Poly1305）加解密，使用 `encryption_nonce`。
- 客户端→服务器用密钥 `c2s`；服务器→客户端用密钥 `s2c`。
- `size` 覆盖整个帧（size + mac + 密文）；`mac` 为 16 字节；其余为密文。

`otc-crypto` 中的 `seal_packet` / `open_packet` 就是实现这一布局。

## 实现要点

- 所有密钥材料（`X25519KeyPair`、`DerivedKeys`、`SessionCipher` 上下文）在
  drop 时通过 `crypto_wipe` 清零。
- 独立 MVP 在 `otc-link-smoke --protocol` / 本地运行时会跳过真实握手；此时认证/加密包携带占位
  （空）负载。生产路径使用上面的完整流程。

## 参考

- Crate：`otc-crypto`。
- 上游：`refs/OpenTTD/src/network/network_crypto.cpp`。
