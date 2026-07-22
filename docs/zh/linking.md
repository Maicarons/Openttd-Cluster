# 链接

## 已验证路径

### A. C++ 宿主 + DLL

```bash
cargo build -p otc-ffi --release
```

### B. Rust C ABI smoke

```bash
cargo run -p otc-link-smoke
```

### C. MSVC 静态链接

Windows 下的 OpenTTD / JGRPP 集成优先使用 MSVC 工具链。

`cpp-bridge/cmake/OtcServer.cmake` 是当前桥接入口。
