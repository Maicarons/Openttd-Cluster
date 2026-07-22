# FFI

## 线程模型

- C++ 仿真保持单主线程
- Rust 网络运行在 `OtcEngine` 内部的 tokio runtime
- `otc_server_on_frame` 和 `otc_server_poll` 只应从主线程调用
- Rust 回调 C++ 时，必须把工作重新排回主线程队列

## ABI

`cpp-bridge/otc_ffi.h` 暴露了初始化、帧推进、在线客户端数、指标文本和快照触发等接口。

更多调用示例见英文版 [ffi](../ffi)。
