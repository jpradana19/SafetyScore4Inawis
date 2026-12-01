# SafetyScore4Inawis

Marine Impact-Based Forecast (IBF) stack for vessel-tailored metocean products.

Two Rust watch-workers read the same OFS baserun (`wave` + `flow` + `atmos`) and write **separate product trees**. A FastAPI service resolves vessel class and can join a point to the hourly safety score.

| Component | Role | Cadence / type |
|-----------|------|----------------|
| [`vessel_safety_score/`](vessel_safety_score/) | Hourly float safety score per class | `time × lat × lon` float32 |
| [`vessel_weather_risk/`](vessel_weather_risk/) | Daily-max UTC weather-risk levels (EALD cutpoints on logit \(P\)) | `day × lat × lon` uint8 |
| [`vessel_class_service/`](vessel_class_service/) | Resolve vessel → class; optional join to `safety_score.zarr` | HTTP API |

Classes: **nelayan**, **tongkang**, **ferry**, **kapal_besar**.

## Layout

```text
.
├── docker-compose.yml          # safety + weather-risk workers (+ shared OFS lock)
├── .env.example                # host paths / retention / interval
├── vessel_safety_score/        # Rust worker → inawisshipscore
├── vessel_weather_risk/        # Rust worker → vessel_weather_risk
└── vessel_class_service/       # FastAPI resolve + safety join
```

`notebooks/` and `rnd/` stay local (gitignored) for exploration and design notes.

## Data flow

```text
OFS /data/raid0/zarr/ofs-latest/<baserun>/
  wave.zarr + flow.zarr + atmos.zarr (u10/v10)
        │
        ├─► vessel_safety_worker  ──► /data/raid0/zarr/inawisshipscore/<baserun>/
        │                               safety_score.zarr + metadata.json + _SUCCESS
        │
        └─► vessel_weather_risk_worker ──► /data/raid0/zarr/vessel_weather_risk/<baserun>/
                                            risk.zarr (uint8 levels) + risk_manifest.json + _SUCCESS

AIS / registries ──► vessel_class_service ──► /v1/vessel/resolve | /v1/vessel/safety
```

Both workers:

- mount OFS **read-only**
- write only under their own product root (never into the OFS parent)
- share `--io-lock /locks/ofs.lock` so decode/GC do not run concurrently
- keep the newest `RETENTION` complete baseruns (GC is scoped to that product root)

Weather risk aggregates each UTC calendar day to `max(level)` and stores the slice at **00:00 UTC**. Safety score stays hourly.

Weather-risk uint8 legend: `0` no data · `2` low · `3` moderate · `4` high.

## Quick start (workers)

Build release binaries into each crate’s `deploy/` (used by `Dockerfile.prebuilt`):

```bash
cd vessel_safety_score && cargo build --release \
  && mkdir -p deploy && cp target/release/vessel_safety_worker deploy/

cd ../vessel_weather_risk && cargo build --release \
  && mkdir -p deploy && cp target/release/vessel_weather_risk_worker deploy/
```

Compose from repo root:

```bash
cp .env.example .env
# edit paths if needed:
#   OFS_INPUT_ROOT=/data/raid0/zarr/ofs-latest
#   SAFETY_OUTPUT_ROOT=/data/raid0/zarr/inawisshipscore
#   WEATHER_RISK_OUTPUT_ROOT=/data/raid0/zarr/vessel_weather_risk
docker compose build
docker compose up -d
docker compose ps
```

Containers run with `network_mode: none`, non-root `${HOST_UID}:${HOST_GID}`, read-only rootfs, and dropped capabilities.

One-shot / dry-run (host):

```bash
./vessel_safety_score/target/release/vessel_safety_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/raid0/zarr/inawisshipscore \
  --config-dir vessel_safety_score/config \
  --baserun 202611301200 --once

./vessel_weather_risk/target/release/vessel_weather_risk_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/raid0/zarr/vessel_weather_risk \
  --config-dir vessel_weather_risk/config \
  --dry-run
```

## Environment (root `.env`)

| Variable | Purpose |
|----------|---------|
| `OFS_INPUT_ROOT` | Shared OFS input (mounted `:ro`) |
| `SAFETY_OUTPUT_ROOT` | Hourly safety score product root |
| `WEATHER_RISK_OUTPUT_ROOT` | Daily weather-risk product root |
| `INTERVAL_SECS` | Watch poll interval (compose default 300) |
| `RETENTION` | Keep N newest complete outputs |
| `HOST_UID` / `HOST_GID` | Container file ownership |

Per-crate `.env.example` files remain for standalone/local runs.

## Vessel class API

Runs separately (own compose under `vessel_class_service/`):

```bash
cd vessel_class_service
cp .env.example .env
cp secrets/providers.env.example secrets/providers.env   # optional GISIS/Equasis
docker compose up -d
curl -s http://127.0.0.1:18088/healthz
```

- `GET /v1/vessel/resolve?imo=&mmsi=&callsign=&name=`
- `GET /v1/vessel/safety?...` (+ optional `baserun`)

## Docs

| Path | Content |
|------|---------|
| [`vessel_safety_score/README.md`](vessel_safety_score/README.md) | Hourly safety score worker |
| [`vessel_weather_risk/README.md`](vessel_weather_risk/README.md) | Daily weather-risk worker, CLI, levels |
| [`vessel_class_service/README.md`](vessel_class_service/README.md) | Resolve API & provider cascade |
