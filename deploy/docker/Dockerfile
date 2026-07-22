FROM rust:1.85-bookworm AS builder
WORKDIR /src
COPY . .
RUN cargo build --release -p otc-controller -p otc-worker -p otc-gateway -p clusterctl

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/otc-controller /usr/local/bin/
COPY --from=builder /src/target/release/otc-worker /usr/local/bin/
COPY --from=builder /src/target/release/otc-gateway /usr/local/bin/
COPY --from=builder /src/target/release/clusterctl /usr/local/bin/
COPY config /etc/otc
ENV RUST_LOG=info
EXPOSE 7900 7901 3979 7980
CMD ["otc-controller", "--config", "/etc/otc/controller.yaml"]