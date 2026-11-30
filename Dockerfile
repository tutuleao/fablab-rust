# Fab Lab server (Rust), single image.
# Build context: the repo root (C:\Users\Aluno\fablab-rust)
FROM rust:1-slim-bookworm AS build
WORKDIR /src/rust/app

# Cache the dependency build before copying the app source.
COPY rust/app/Cargo.toml rust/app/Cargo.lock ./
RUN mkdir -p src && echo "fn main() {}" > src/main.rs \
    && cargo build --release --locked

COPY rust/app/src ./src
RUN touch src/main.rs && cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /src/rust/app/target/release/server /app/server
COPY public /app/public
ENV PUBLIC_DIR=/app/public
EXPOSE 3000
CMD ["/app/server"]
