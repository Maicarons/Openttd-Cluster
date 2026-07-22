# 性能

当前仓库包含以下本地基准：

```bash
cargo run -p otc-bench --release -- --clients 32 --rounds 2 --frames 200000
cargo run -p otc-bench --release -- --crypto --clients 16 --rounds 2
```

这些结果用于观察：

- mock join 的吞吐
- crypto join 的吞吐
- frame 推进开销

与上游 dedicated 的逐项对比仍需要相同硬件、相同 save、相同 NewGRF 基线。
