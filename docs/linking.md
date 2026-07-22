# Linking OTC into OpenTTD

## Proven on this machine

### A. C++ host + DLL (MinGW)

```bash
cargo build -p otc-ffi --release
g++ -std=c++17 -Icpp-bridge cpp-bridge/link-smoke/main.cpp \
  -o target/release/otc_link_smoke.exe \
  target/release/otc_ffi.dll.lib -lws2_32 -luserenv -lntdll -lbcrypt -ladvapi32
# run with DLL on PATH
./target/release/otc_link_smoke.exe
```

### B. Rust C ABI smoke

```bash
cargo run -p otc-link-smoke
```

### C. MSVC static link (recommended for full OpenTTD on Windows)

Rust default host is `x86_64-pc-windows-msvc`. Static `otc_ffi.lib` must be linked with **MSVC**, not MinGW.

```cmake
cmake -G "Visual Studio 17 2022" -A x64 -DOTC_SERVER=ON ...
```

## Inject into OpenTTD tree

```powershell
powershell -File scripts/inject_otc_into_openttd.ps1
# then configure OpenTTD:
#   -DOTC_SERVER=ON
# and ensure base graphics set is available for a full dedicated build
```

CMake module: `cpp-bridge/cmake/OtcServer.cmake`  
Bridge: `cpp-bridge/otc_bridge.cpp` + `otc_ffi.h`

## Full dedicated binary blockers

1. Base graphics / baseset must be present for OpenTTD to produce a runnable dedicated binary
2. Toolchain must match rustc ABI (MSVC↔MSVC or gnu↔gnu)
3. Call `OtcServerStart` / `OtcServerOnFrame` from dedicated main loop (integration points still optional hooks)
