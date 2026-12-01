# Vessel Weather Risk Worker

Rust watch-worker: OFS metocean → **daily-max UTC** uint8 weather-risk layers per vessel class (EALD cutpoints on logit \(P\)).

**Cadence differs from `vessel_safety_score`:** safety score is hourly float; this product aggregates each UTC calendar day to `max(level)` and stores the slice at **00:00 UTC**. The `time` axis length is the number of forecast days, not the hourly length (for example 241).

## Docs

| Doc | Role |
|-----|------|
| [`../rnd/vessel_weather_risk_service_plan.md`](../rnd/vessel_weather_risk_service_plan.md) | Product contract (cutpoints, daily aggregation, output layout) |
| [`../rnd/vessel_weather_risk_agent_registry.md`](../rnd/vessel_weather_risk_agent_registry.md) | Relay step status |
| [`../rnd/vessel_weather_risk_agent_prompts.md`](../rnd/vessel_weather_risk_agent_prompts.md) | Copy-paste prompts per step |
| [`../rnd/vessel_weather_risk_layer_research.md`](../rnd/vessel_weather_risk_layer_research.md) | EALD / cutpoint research |

## Output

```text
/data/raid0/zarr/vessel_weather_risk/
  <YYYYMMDDHHMM>/
    risk.zarr/                 # time × lat × lon, time = 00:00 UTC
      risk_nelayan/            # uint8
      risk_tongkang/
      risk_ferry/
      risk_kapalbesar/
      lat/ lon/ time/          # time: int32 hours since 1970-01-01
    risk_manifest.json         # method EALD-BMKG-2026, temporal_aggregation daily_max_utc
    _SUCCESS
  latest/
    baserun.txt
    status.json
```

| Value | Meaning |
|------:|---------|
| 0 | No data |
| 2 | Low |
| 3 | Moderate |
| 4 | High |

Daily rule: hourly levels are bucketed into UTC calendar days `[00:00, 24:00)`. Each pixel/class stores `max` of valid hours that day (all invalid → `0`). A partial day at the end of the horizon is still aggregated. Do **not** write to `/data/raid0/zarr/risk_score`.

## Build (no host root installs)

```bash
cd /home/opn/apps/inawisibf/vessel_weather_risk
cargo build --release
mkdir -p deploy && cp target/release/vessel_weather_risk_worker deploy/
```

## Docker

Compose hidup di root repo, bersama safety score. Tiap crate tetap punya Dockerfile sendiri. Keduanya membaca OFS yang sama dan menulis ke subdirektori sendiri. GC hanya menghapus baserun lengkap di dalam output root produk itu.

```bash
cd /home/opn/apps/inawisibf
cp .env.example .env
# OFS_INPUT_ROOT=/data/raid0/zarr/ofs-latest
# WEATHER_RISK_OUTPUT_ROOT=/data/raid0/zarr/vessel_weather_risk
# SAFETY_OUTPUT_ROOT=/data/raid0/zarr/inawisshipscore
# RETENTION=3  INTERVAL_SECS=300  HOST_UID/GID
docker compose build
docker compose up -d
```

`network_mode: none`, input `:ro`, user `${HOST_UID}:${HOST_GID}`, config di `/usr/local/share/vessel_weather_risk/config`. Perintah default mem-poll `INTERVAL_SECS`, menyimpan `RETENTION` output lengkap, dan memegang `--io-lock /locks/ofs.lock` selama decode serta GC.

## CLI

Binary: `vessel_weather_risk_worker`.

| Flag | Role |
|------|------|
| `--input-root` | OFS root (default `/input`) |
| `--output-root` | Product root (default `/output`) |
| `--config-dir` | `coefs.json` + `cutpoints.json` |
| `--baserun` | Force one `YYYYMMDDHHMM` id |
| `--once` | One cycle, then exit |
| `--dry-run` | Print the pending baserun; do not write |
| `--retention` | Keep this many newest complete outputs (default 3); also the input window |
| `--no-gc` | Skip deletion of older output baseruns |
| `--interval-secs` | Watch poll interval. `0` is one cycle (same as `--once`) |
| `--io-lock` | Lock file held during baserun processing and output GC. Omit for a single local worker |

Watch mode (interval > 0, and not `--once` / `--dry-run`) polls and processes the newest pending baserun inside the retention window.

Host:

```bash
./target/release/vessel_weather_risk_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/raid0/zarr/vessel_weather_risk \
  --config-dir config \
  --dry-run

./target/release/vessel_weather_risk_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/raid0/zarr/vessel_weather_risk \
  --config-dir config \
  --baserun 202611301200 \
  --once
```

Container (extra args replace the compose command):

```bash
cd /home/opn/apps/inawisibf
docker compose run -T --rm --no-deps vessel-weather-risk-worker \
  --input-root /input \
  --output-root /output \
  --config-dir /usr/local/share/vessel_weather_risk/config \
  --dry-run

docker compose run -T --rm --no-deps vessel-weather-risk-worker \
  --input-root /input \
  --output-root /output \
  --config-dir /usr/local/share/vessel_weather_risk/config \
  --baserun 202611301200 \
  --once
```
