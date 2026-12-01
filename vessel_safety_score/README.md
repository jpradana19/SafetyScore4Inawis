# Vessel Safety Score Worker (v2)

Rust watch-worker: OFS `wave` + `flow` + **`atmos.u10/v10`** → hourly **`safety_score.zarr`** (4 kelas).

Spek: [`../rnd/vessel_safety_score_service_plan.md`](../rnd/vessel_safety_score_service_plan.md)

## Output

```text
/data/raid0/zarr/inawisshipscore/<baserun>/safety_score.zarr/   # time×lat×lon × nelayan|tongkang|ferry|kapal_besar
/data/raid0/zarr/inawisshipscore/<baserun>/metadata.json
/data/raid0/zarr/inawisshipscore/<baserun>/_SUCCESS
/data/raid0/zarr/inawisshipscore/latest/baserun.txt
/data/raid0/zarr/inawisshipscore/latest/status.json
```

GeoJSON / AIS loop v1 **bukan** kontrak produk lagi (resolve kapal → `vessel_class_service`).

## Operasi

```bash
cd /home/opn/apps/inawisibf/vessel_safety_score
cargo build --release
mkdir -p deploy && cp target/release/vessel_safety_worker deploy/

cd /home/opn/apps/inawisibf
cp .env.example .env
docker compose build vessel-safety-worker
docker compose up -d
```

Compose root menjalankan worker ini bersama weather risk. Keduanya memakai `Dockerfile.prebuilt` masing-masing, input OFS yang sama (`:ro`), dan output terpisah. GC hanya menghapus baserun lengkap di dalam output root produk itu. `--io-lock /locks/ofs.lock` menahan decode dan GC supaya tidak berjalan bersamaan.

Lokal:

```bash
./target/release/vessel_safety_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/raid0/zarr/inawisshipscore \
  --config-dir config \
  --baserun 202611190000 \
  --once
```
