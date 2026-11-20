# Vessel Class Service

FastAPI service: resolve vessel **utc_time / lat / lon / vessel_class**, optionally join to `safety_score.zarr`.

Spek: [`../rnd/vessel_safety_score_service_plan.md`](../rnd/vessel_safety_score_service_plan.md) §4–§5.

## Endpoints

- `GET /healthz`
- `GET /v1/vessel/resolve?imo=&mmsi=&callsign=&name=`
- `GET /v1/vessel/safety?...` (+ optional `baserun`)

## Run (host)

```bash
cd /home/opn/apps/inawisibf/vessel_class_service
python3 -m venv .venv && . .venv/bin/activate
pip install -r requirements.txt
cp .env.example .env
cp secrets/providers.env.example secrets/providers.env   # isi GISIS/Equasis bila ada
export AIS_INPUT_ROOT=/data/comp/apps_devel/api-vessel/data/parquet
export OUTPUT_ROOT=/data/comp/apps_devel/inawisshipscore
uvicorn app.main:app --host 0.0.0.0 --port 18088
```

Port default **18088** (8088 di host ini dipakai `opendap-server`).

Cascade tipe: AIS → histori → GISIS → Equasis → ITU → Digitraffic → Waykite → class registers.  
**MarineTraffic / VesselFinder tidak dipakai** (butuh akun berbayar).

## Docker

```bash
cp .env.example .env
cp secrets/providers.env.example secrets/providers.env   # isi GISIS/Equasis
docker compose build
docker compose up -d
curl -s http://127.0.0.1:18088/healthz
```

Cache SQLite: `$OUTPUT_ROOT/vessel_resolve_cache/resolve.db`.
