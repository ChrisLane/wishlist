FROM rust:1.100-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY migrations ./migrations
COPY src ./src
COPY templates ./templates
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 tar && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/wishlist /usr/local/bin/wishlist
COPY static ./static
RUN mkdir -p /data/wishlist-images && chown -R 10001:10001 /data
ENV PORT=3000
EXPOSE 3000
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/wishlist"]
