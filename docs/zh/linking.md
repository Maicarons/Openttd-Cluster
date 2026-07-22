# 打过补丁的主程序链接

这一页说明 JGRPP 主程序怎样把 Rust 运行时链接进可执行文件。正常发布应面向当前维护的 JGRPP 基线，而不是随意停在旧标签。升级基线前，先看 [跟进 JGRPP 上游](./jgrpp-upstream)。

## 这个构建做什么

Rust 会先编成一个静态库。打过补丁的 JGRPP 可执行文件在构建时把这个库链接进去。

在 Windows 上要用 MSVC。这个仓库里的主程序构建目标是 `x86_64-pc-windows-msvc`。

## 构建步骤

```powershell
powershell -ExecutionPolicy Bypass -File scripts/prepare_jgrpp_otc_client.ps1 -Source refs/jgrpp -Destination target/jgrpp-otc-client
cmake -S target/jgrpp-otc-client -B target/jgrpp-otc-client-build -G "Visual Studio 17 2022" -A x64 -DOPTION_DEDICATED=ON -DOTC_SERVER=ON -DOTC_ROOT=G:\GitHub\Openttd-Cluster
cmake --build target/jgrpp-otc-client-build --target openttd --config RelWithDebInfo
```

## 从哪里启动

从 CMake 构建根目录启动 `openttd.exe`：

```powershell
$env:OTC_GAME_PORT = "13979"
$env:OTC_ADMIN_PORT = "13977"
Start-Process target\jgrpp-otc-client-build\RelWithDebInfo\openttd.exe -ArgumentList @("-D","127.0.0.1:13980","-g") -WorkingDirectory target\jgrpp-otc-client-build
```

如果你直接在 `RelWithDebInfo` 子目录里启动，JGRPP 可能找不到它需要的生成数据。

## 这个构建证明什么

- Rust 的静态库可以链接进主程序；
- C++ 桥接层可以调用 Rust；
- 同一个进程可以同时暴露原生 JGRPP 端口和 OTC 端口。

## 怎么验证链接成功

```powershell
cargo run -p otc-standalone -- --smoke-existing --strict-auth --game-port 13979 --admin-port 13977
```

预期输出：

```text
smoke existing ok game=13979 admin=13977
```

## 如果链接失败

- 用 MSVC 生成器，不要用 MinGW；
- 确认 `OTC_SERVER=ON`；
- 确认 `OTC_ROOT` 指向这个仓库；
- 确认先准备好了 `refs/jgrpp` 或其他有效的 JGRPP 源码树。
