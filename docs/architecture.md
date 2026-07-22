# Architecture (OTC 0.3)

```
openttd executable
├── C++ OpenTTD/JGRPP sim (DoCommand, saveload, map)
└── Rust staticlib (otc-ffi / otc-engine)
    ├── otc-game-server   TCP game protocol
    ├── otc-admin-server  admin v3
    ├── otc-udp-query     discovery
    ├── otc-cluster       multi-node directory
    ├── otc-storage       snapshots
    └── otc-metrics       /metrics HTTP
```

Simulation stays in C++; Rust owns networking, session SM, admin, cluster control plane, and metrics.

See `plan.md` for rewrite boundaries and client status machine.
