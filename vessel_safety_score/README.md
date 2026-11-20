# Vessel Safety Score Worker (v2)

Rust watch-worker: OFS `wave` + `flow` + **`atmos.u10/v10`** → hourly **`safety_score.zarr`** (4 kelas).

Spek: [`../rnd/vessel_safety_score_service_plan.md`](../rnd/vessel_safety_score_service_plan.md)

## Output

```text
inawisshipscore/<baserun>/safety_score.zarr/   # time×lat×lon × nelayan|tongkang|ferry|kapal_besar
inawisshipscore/<baserun>/metadata.json
inawisshipscore/<baserun>/_SUCCESS
inawisshipscore/latest/baserun.txt
inawisshipscore/latest/status.json
```

GeoJSON / AIS loop v1 **bukan** kontrak produk lagi (resolve kapal → `vessel_class_service`).

## Operasi

```bash
cd /home/opn/apps/inawisibf/vessel_safety_score
cp .env.example .env
cargo build --release
mkdir -p deploy && cp target/release/vessel_safety_worker deploy/
docker compose build

docker compose run --rm vessel-safety-worker \
  --input-root /input \
  --output-root /output \
  --config-dir /usr/local/share/vessel_safety/config \
  --baserun 202611190000 \
  --once

docker compose up -d   # INTERVAL_SECS=300
```

Lokal:

```bash
./target/release/vessel_safety_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/comp/apps_devel/inawisshipscore \
  --config-dir config \
  --baserun 202611190000 \
  --once
```
