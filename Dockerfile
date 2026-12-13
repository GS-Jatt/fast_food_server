# syntax=docker/dockerfile:1

# ---- build ----
FROM rust:1.95-slim-bookworm AS builder
WORKDIR /app

# Build dependencies first against placeholder sources so this layer is
# cached until Cargo.toml or Cargo.lock change.
COPY Cargo.toml Cargo.lock build.rs ./
RUN mkdir src migrations \
    && echo "fn main() {}" > src/main.rs \
    && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

COPY src ./src
COPY migrations ./migrations
# The placeholder build left newer artifacts; touch so cargo rebuilds ours.
RUN touch src/main.rs src/lib.rs \
    && cargo build --release --locked

# ---- runtime ----
# Distroless: glibc, CA certificates and a non-root user, no shell.
# Migrations are embedded in the binary by sqlx::migrate!.
FROM gcr.io/distroless/cc-debian12:nonroot AS runtime
COPY --from=builder /app/target/release/fast_food_server /usr/local/bin/fast_food_server
USER nonroot
ENV PORT=8080
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/fast_food_server"]
