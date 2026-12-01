# zarrs 0.23+ needs rustc >= 1.91 — use rust:latest.
# Fast local alternative (host cargo already built): Dockerfile.prebuilt
FROM rust:latest AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
COPY config ./config
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -g 1001 app \
    && useradd -u 1001 -g app -m app
COPY --from=builder /app/target/release/vessel_weather_risk_worker /usr/local/bin/
COPY --from=builder /app/config /usr/local/share/vessel_weather_risk/config
USER 1001:1001
ENTRYPOINT ["/usr/local/bin/vessel_weather_risk_worker"]
