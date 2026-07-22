# 架构

```text
openttd executable
├── C++ OpenTTD/JGRPP sim (DoCommand, saveload, map)
└── Rust staticlib / runtime
    ├── otc-game-server   TCP game protocol
    ├── otc-admin-server  admin v3
    ├── otc-udp-query     discovery
    ├── otc-cluster       multi-node directory
    ├── otc-storage       snapshots
    └── otc-metrics       /metrics HTTP
```

当前的分层目标是：

- 仿真仍留在 C++。
- Rust 负责网络、会话状态机、管理端、集群控制面和指标。
- `otc-engine` 负责把这些 crate 组装成可运行运行时。

更多边界说明请看英文版 [architecture](../architecture) 和 `plan.md`。
