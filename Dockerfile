# syntax=docker/dockerfile:1

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY contract contract
# SQLCipher and OpenSSL are compiled in (rusqlite's bundled-sqlcipher-vendored-openssl), and so is sqlite-vec.
RUN cargo build --release --bin personal-assistant --bin connector-gmail

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 10001 --create-home --shell /usr/sbin/nologin assistant \
 && mkdir /data && chown assistant /data
COPY --from=build /src/target/release/personal-assistant /src/target/release/connector-gmail /app/
USER assistant
WORKDIR /data
# /data holds the database, encrypted with the passphrase typed on the unlock page.
ENV PA_HOST=0.0.0.0 \
    PA_PORT=8080 \
    PA_DB_PATH=/data/personal-assistant.db \
    PA_DB_ENCRYPTED=true
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/app/personal-assistant"]
