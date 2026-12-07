FROM rust:1.100-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked && rm -rf src target/release/wishlist target/release/deps/wishlist-*
COPY migrations ./migrations
COPY src ./src
COPY templates ./templates
# Copied files can be older than the placeholder build above, which would make
# cargo keep the empty placeholder binary.
RUN touch src/main.rs && cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 tar && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/wishlist /usr/local/bin/wishlist
COPY static ./static
RUN mkdir -p /data/wishlist-images && chown -R 10001:10001 /data
ENV PORT=3000
EXPOSE 3000
USER 10001:10001
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 CMD ["/usr/local/bin/wishlist", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/wishlist"]
