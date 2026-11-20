# Rencana Implementasi Vessel Safety Score Worker

Dokumen handoff kerja implementasi (bukan spek kontrak produk).  
Spek produk: [`vessel_safety_score_service_plan.md`](vessel_safety_score_service_plan.md) **v2**.

> ## Status terhadap spek v2
>
> - **`vessel_safety_worker` (Rust):** diimplementasikan v2 — angin `atmos.u10/v10`, output `safety_score.zarr` `(T,Y,X)×4`, dry-run baserun `202611190000` → `(241,1200,2200)`.
> - **`vessel_class_service` (FastAPI):** di-scaffold — AIS watcher + `/v1/vessel/resolve` + `/v1/vessel/safety` join zarr; cascade Digitraffic/Waykite/GISIS/Equasis (+ stubs ber-key).
>
> Artefak GeoJSON v1 di disk boleh tetap ada; path produksi v2 tidak menulis GeoJSON.

---

## Kontrak v2 (ringkas)

| Service | Output / API |
|---------|----------------|
| `vessel_safety_worker` | `<baserun>/safety_score.zarr`, `metadata.json`, `_SUCCESS`, `latest/*` |
| `vessel_class_service` | `GET /v1/vessel/resolve`, `GET /v1/vessel/safety`, cache `vessel_resolve_cache/resolve.db` |

Lihat spek §3–§5 untuk detail angin atmos, cascade tipe, dan join.

---

## Operasi

```bash
# Safety worker
cd /home/opn/apps/inawisibf/vessel_safety_score
cargo build --release
./target/release/vessel_safety_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/comp/apps_devel/inawisshipscore \
  --config-dir config --baserun 202611190000 --once

# Resolve service
cd /home/opn/apps/inawisibf/vessel_class_service
python3 -m venv .venv && . .venv/bin/activate
pip install -r requirements.txt
cp .env.example .env && cp secrets/providers.env.example secrets/providers.env
AIS_INPUT_ROOT=/data/comp/apps_devel/api-vessel/data/parquet \
OUTPUT_ROOT=/data/comp/apps_devel/inawisshipscore \
uvicorn app.main:app --host 0.0.0.0 --port 8088
```

Catatan: `safety_score.zarr` ditulis format **Zarr v3** (crate `zarrs`); baca dengan **Python zarr ≥ 3**.
