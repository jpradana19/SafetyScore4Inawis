# Spek Produk v2 — Vessel Safety Score (Zarr jam-an) + Vessel Resolve API

Dokumen handoff untuk **agent implementasi**. Baca penuh sebelum mengubah kode.

| Field | Nilai |
|-------|--------|
| Versi spek | **2.0** |
| Status | Spek produk (refactor dari implementasi v1) |
| Spek lama / GeoJSON | **Deprecated** — lihat catatan di [`vessel_safety_score_implementation_plan.md`](vessel_safety_score_implementation_plan.md) |
| Kode safety worker (ada) | [`../vessel_safety_score/`](../vessel_safety_score/) — perlu refactor ke v2 |
| Kode resolve service | **baru** — `../vessel_class_service/` (belum ada) |
| Output safety | `/data/comp/apps_devel/inawisshipscore/<baserun>/safety_score.zarr` |
| Cache resolve | `/data/comp/apps_devel/inawisshipscore/vessel_resolve_cache/` |

---

## 0. Ringkasan perubahan v1 → v2

| Aspek | v1 (sekarang) | v2 (target) |
|-------|---------------|-------------|
| Output utama | GeoJSON sebaran + vessels + `safety_grids.zarr` 2D | **Hanya** `safety_score.zarr` berdimensi **time** |
| Angin | `wave.uwnd/vwnd` | **`atmos.u10/v10`** (regrid + interp) |
| Cadence skor | 1 slice (time≈0) | **1 jam** sepanjang forecast |
| AIS → skor | Loop B tulis GeoJSON points | **Vessel resolve API** → FE join ke zarr |
| Tipe kapal | Map `ship_type` AIS saja | AIS → histori → **GISIS → Equasis → …** cascade |
| Response resolve | — | **`utc_time`, `lat`, `lon`, `vessel_class`** |

**Jangan** hapus notebook/riset (`model.ipynb`, `logit_models.pkl`). GeoJSON v1 boleh dibiarkan di disk lama; worker v2 tidak menulis GeoJSON sebagai kontrak produk.

---

## 1. Tujuan produk

1. Produksi **sebaran safety score** 4 kelas kapal (Nelayan, Tongkang, Ferry, Kapal Besar) dari metocean (angin atmos, gelombang, arus) sebagai **zarr jam-an**.
2. Service **resolve kapal**: frontend kirim IMO/MMSI/id → dapat **timestamp AIS terakhir**, **lat/lon**, **tipe kapal (4 kelas)**; jika tipe AIS kosong, enrich dari GISIS + sumber sekunder.
3. **Join** resolve → safety score: tipe memilih layer zarr, waktu memilih jam terdekat, lat/lon sample spasial.

### Input referensi

| Sumber | Path / URL |
|--------|------------|
| OFS baserun contoh | `/data/raid0/zarr/ofs-latest/202611181200` |
| AIS parquet | `/data/comp/apps_devel/api-vessel/data/parquet/YYYY/mm/dd/*.parquet` (~5 menit) |
| GISIS | https://gisis.imo.org/Public/SHIPS/Default.aspx |
| Login IMO | https://webaccounts.imo.org/ |
| Equasis | https://www.equasis.org/ |
| Output root | `/data/comp/apps_devel/inawisshipscore` |

### Frekuensi data OFS (baserun `202611181200`)

| Store | dt | Grid | Catatan |
|-------|-----|------|---------|
| `wave.zarr` | **1 jam** (241 step) | 1200×2200, lat −15…15, lon 90…145 | `hs` (m); **jangan** pakai `uwnd/vwnd` untuk angin skor |
| `flow.zarr` | **1 jam** | **sama** wave | `u`,`v` cm/s, `depth=0` |
| `atmos.zarr` | **3 jam** (121 step) | 500×950, domain lebih luas | `u10`,`v10` **m s⁻¹** — **sumber angin** |

---

## 2. Arsitektur dua service

```mermaid
flowchart LR
  ofs["OFS wave+flow+atmos"] --> scoreSvc["vessel_safety_worker\nRust watch"]
  scoreSvc --> zarrOut["safety_score.zarr\ntime lat lon x 4 kelas"]
  ais["AIS parquet ~5min"] --> resolveSvc["vessel_class_service\nFastAPI + watcher"]
  providers["GISIS Equasis ITU\nDigitraffic Waykite ..."] --> resolveSvc
  resolveSvc --> cache["vessel_resolve_cache\nSQLite"]
  fe["Frontend"] -->|"imo/mmsi/id"| resolveSvc
  resolveSvc -->|"utc_time lat lon vessel_class"| fe
  fe -->|"nearest time + lon/lat + class"| zarrOut
```

| Service | Peran | Network Docker |
|---------|-------|----------------|
| `vessel_safety_worker` | OFS → `safety_score.zarr` | `network_mode: none` OK |
| `vessel_class_service` | AIS cache + enrich tipe + HTTP resolve/safety | **butuh network** (GISIS/Equasis/…) |

### Alur frontend (dikunci)

1. FE → `GET /v1/vessel/resolve?imo=&mmsi=&…`
2. API → `{ utc_time, lat, lon, vessel_class, vessel_class_key, … }`
3. FE (atau `GET /v1/vessel/safety`) sample zarr: layer = `vessel_class_key`, time = nearest hour ke `utc_time`, space = bilinear `(lon,lat)`.

---

## 3. Service A — `vessel_safety_worker` (Rust)

### 3.1 Output kontrak (satu-satunya output produk skor)

```text
/data/comp/apps_devel/inawisshipscore/
  <baserun>/                          # e.g. 202611181200
    safety_score.zarr/
    metadata.json
    _SUCCESS
  latest/
    baserun.txt                       # pointer baserun aktif
    status.json                       # ringkas: baserun, time_range, created_at
```

**Bukan** kontrak v2: `sebaran_*.geojson`, `vessels_safety.geojson`, `safety_grids.zarr` 2D (nama lama).

### 3.2 Schema `safety_score.zarr`

| Item | Spesifikasi |
|------|-------------|
| dims | `time`, `lat`, `lon` |
| `time` | axis jam-an = **irisan** time wave ∩ flow yang masih bisa di-bracket atmos |
| `lat`,`lon` | copy dari **wave** grid (1200×2200) |
| variables (float32) | `nelayan`, `tongkang`, `ferry`, `kapal_besar` — safety score 0–100 |
| fill | NaN di land / di luar atmos bracket |
| attrs (root atau tiap var) | lihat di bawah |

**Root attrs wajib:**

```json
{
  "coefs_version": "notebook-2024-02-09",
  "wind_source": "atmos.u10/v10",
  "wind_unit": "knot",
  "ms_to_knot": 1.94384,
  "temporal_align": "linear_interp_3h_to_1h",
  "spatial_regrid": "bilinear_atmos_to_wave",
  "wave_vars": "hs",
  "flow_vars": "u,v@depth=0",
  "score_formula": "S=(1-sigmoid(b0+b1*angin+b2*hs+b3*arus))*100"
}
```

Driver metocean (`angin_knot`, dll.) **tidak** wajib di zarr produk (hemat storage). Boleh flag debug non-default.

### 3.3 Model logit (tetap)

\[
S = (1-P)\times 100,\quad
P=\sigma(\beta_0 + \beta_1\cdot Angin + \beta_2\cdot Gelombang + \beta_3\cdot Arus)
\]

Koefisien dari [`../vessel_safety_score/config/coefs.json`](../vessel_safety_score/config/coefs.json):

| key | label | const | Angin | Gelombang | Arus |
|-----|-------|-------|-------|-----------|------|
| nelayan | Nelayan | -7.2818 | 0.2851 | 2.9762 | 0.0425 |
| tongkang | Tongkang | -7.4916 | 0.2564 | 2.7330 | 0.0432 |
| ferry | Ferry | -8.5064 | 0.2840 | 2.1571 | 0.0320 |
| kapal_besar | Kapal Besar | -7.4801 | 0.1453 | 1.1492 | 0.0284 |

Unit model: Angin **knot**, Gelombang **m**, Arus **cm/s**.

### 3.4 Algoritma waktu + angin atmos (wajib)

Cadence produk = **1 jam** (= dt wave/flow). Atmos 3 jam → upsample.

Untuk setiap timestep `t` pada time axis wave (yang ada juga di flow):

1. Baca `hs(t)`, `u(t,depth=0)`, `v(t,depth=0)` pada grid wave.
2. `arus_cms = sqrt(u²+v²)`; `gelombang_m = hs`.
3. **Angin dari atmos:**
   - Cari `t0 <= t <= t1` pada time atmos (step 3 jam). Jika `t` di luar `[atmos_first, atmos_last]` → isi NaN untuk slice itu + catat di metadata; atau skip slice.
   - Load `u10`,`v10` di `t0` dan `t1`.
   - **Spatial:** bilinear regrid masing-masing field dari grid atmos → grid wave.
   - **Temporal:**  
     `a = 0` jika `t==t0`; else `a = (t-t0)/(t1-t0)`  
     `u10(t) = (1-a)*u10(t0) + a*u10(t1)` (sama untuk v10).
   - `angin_knot = sqrt(u10(t)² + v10(t)²) * 1.94384`.
4. Untuk tiap kelas: `z = b0 + b1*angin + b2*gelombang + b3*arus`; `P=1/(1+exp(-z))`; `S=(1-P)*100`.
5. Tulis slice `time=t` ke empat variabel zarr.
6. **Memory:** proses **time-by-time** (atau batch time kecil). Jangan hold 4×T×Y×X penuh di RAM. Jangan hold atmos full series jika bisa streaming.

Validasi baserun (pola risk_score): folder 12-digit, `metadata.json`, `conversion.log` berisi `--DONE-- : Zarr update process completed successfully`, ada `wave.zarr` + `flow.zarr` + `atmos.zarr`.

### 3.5 Watch loop safety worker

- Poll interval default **300s** (OFS jarang berubah; tidak perlu 60s untuk skor).
- Jika baserun baru lengkap dan belum `_SUCCESS` / belum `safety_score.zarr` → hitung semua time → atomic publish → `latest/baserun.txt` + `latest/status.json` + `_SUCCESS`.
- **Tidak** ada loop GeoJSON AIS di worker ini.

### 3.6 Docker safety worker

Mirror [`marine-ibf/risk_score_service`](../../marine-ibf/risk_score_service): multi-stage Rust, `network_mode: none`, `user: HOST_UID:HOST_GID`, volumes:

```text
OFS_INPUT_ROOT → /input:ro
OUTPUT_ROOT    → /output
```

`.env.example`:

```bash
OFS_INPUT_ROOT=/data/raid0/zarr/ofs-latest
OUTPUT_ROOT=/data/comp/apps_devel/inawisshipscore
INTERVAL_SECS=300
HOST_UID=1001
HOST_GID=1001
```

CLI:

```bash
vessel_safety_worker --input-root /input --output-root /output --interval-secs 300
vessel_safety_worker --input-root /input --output-root /output --baserun 202611181200 --once
```

### 3.7 Refactor modul Rust (dari pohon v1)

Pertahankan crate di `vessel_safety_score/`. Sesuaikan tanggung jawab:

| File | v2 |
|------|-----|
| `zarr_store.rs` | Baca wave + flow + **atmos**; regrid helper |
| `score.rs` | Logit per slice time |
| `grid_cache.rs` → rename/peran | Tulis **`safety_score.zarr`** ber-time (bukan 2D cache untuk AIS) |
| `pipeline.rs` | Hanya loop OFS → zarr |
| `ais.rs`, `sebaran_geojson.rs`, `publish.rs` vessels | **Deprecate / jangan dipanggil** di path produksi v2 |
| `coefs.rs` | Tetap |

---

## 4. Service B — `vessel_class_service` (baru)

Lokasi kode: `/home/opn/apps/inawisibf/vessel_class_service/`  
Stack dikunci: **Python 3.11+ FastAPI + uvicorn**, Docker **dengan network**, watcher AIS di process yang sama (asyncio background task).

### 4.1 Tujuan

On-the-fly: FE kirim identitas kapal → dapat **waktu terakhir**, **posisi**, **tipe 4 kelas** untuk join ke safety score.

### 4.2 Endpoint

#### `GET /v1/vessel/resolve`

Query (salah satu wajib): `imo`, `mmsi`, `callsign`, `name` (prioritas resolve: IMO → MMSI → callsign → name).

**Response inti (wajib):**

```json
{
  "query": {"imo": "9032161", "mmsi": "525005004"},
  "utc_time": "2026-11-20T00:58:00+07:00",
  "lon": 115.499146,
  "lat": -8.613145,
  "vessel_class": "Ferry",
  "vessel_class_key": "ferry",
  "ship_type_raw": 6,
  "shipTypeRegistered": "Passenger Vessel",
  "type_source": "ais",
  "position_source": "ais",
  "status": "ok",
  "name": "BINAIYA",
  "mmsi": "525005004",
  "imo": "9032161",
  "callSign": "YEVZ",
  "updated_at": "2026-11-20T08:03:33+07:00"
}
```

| Field | Aturan |
|-------|--------|
| `utc_time`, `lat`, `lon` | Selalu dari **AIS cache** terakhir (bukan GISIS) |
| `vessel_class` / `_key` | Hasil algoritma tipe §4.3 |
| `type_source` | `ais` \| `ais_history` \| `gisis` \| `equasis` \| `itu_mars` \| `digitraffic` \| `waykite` \| `class_dnv` \| `class_abs` \| `class_nk` \| `marinetraffic` \| `vesselfinder` \| `null` |
| `status` | `ok` \| `not_found_in_ais` \| `type_unknown` \| `ok_type_external` |

- `not_found_in_ais`: tidak ada posisi/waktu; tipe boleh dari eksternal; **join skor tidak bisa** tanpa posisi.
- `type_unknown`: posisi ada, tipe gagal semua cascade.
- `ok_type_external`: posisi AIS + tipe dari GISIS/sumber lain.

#### `GET /v1/vessel/safety`

Query: sama resolve + opsional `baserun` (default = `latest/baserun.txt`).

Alur: resolve → join zarr §5 → tambah:

```json
{
  "safety_score": 87.4,
  "score": 87,
  "score_time": "2026-11-20T01:00:00Z",
  "time_delta_minutes": 2,
  "baserun": "202611190000",
  "status": "ok"
}
```

#### `GET /healthz`

`{"ok": true}`

### 4.3 Algoritma resolve tipe

1. Normalize query; lookup SQLite cache by imo/mmsi.
2. Ambil **posisi + utc_time** dari tabel AIS latest (ingest parquet).
3. Jika `ship_type` ∈ {2,3,4,5,6,7,8,9} → map §4.5; `type_source=ais`.
4. Else coba **histori lokal** `mmsi → last_nonnull_ship_type` dari parquet lampau; `type_source=ais_history`.
5. Else jalankan **cascade eksternal** §4.4 (stop di hit pertama yang mapable).
6. Persist hasil tipe ke cache.
7. Return response §4.2.

### 4.4 Cascade sumber tipe (setelah AIS gagal)

Stop pada sumber pertama yang memberi tipe yang bisa di-map ke 4 kelas.

| Pri | Sumber | Auth | Lookup | Field tipe | Catatan | Secrets |
|-----|--------|------|--------|------------|---------|---------|
| 0 | AIS parquet + histori lokal | none | mmsi/imo | `ship_type` / registered | Primer posisi+waktu; `/data/comp/apps_devel/api-vessel/data/parquet/YYYY/mm/dd` | — |
| 1 | **GISIS** Ship Particulars | IMO web account | IMO→MMSI→callsign→name | ship/vessel type | https://gisis.imo.org/Public/SHIPS/Default.aspx ; login https://webaccounts.imo.org/ | `GISIS_USERNAME`, `GISIS_PASSWORD` |
| 2 | **Equasis** | free account | IMO | ship type | https://www.equasis.org/ | `EQUASIS_USERNAME`, `EQUASIS_PASSWORD` |
| 3 | **ITU MARS** Ship Station | free | MMSI, callsign, name, vessel ID | general classification | https://www.itu.int/mmsapp/ShipStation/list — hanya jika string mapable | — |
| 4 | **Digitraffic** AIS vessels | free API | MMSI | AIS `type` 0–99 | `GET https://meri.digitraffic.fi/api/ais/v1/vessels` (cakupan partial) | — |
| 5 | **Waykite** vessels | public HTTP | `imo:` / `mmsi:` | `ship_type`, `ship_category` | https://waykite.com/docs/api/vessels/get | — |
| 6 | **Class registers** DNV / ABS / ClassNK | free web | IMO / name | type di class record | Hanya kapal di society tsb | — |
| 7 | **MarineTraffic** Search API | paid | IMO / MMSI | `TYPE_NAME` | https://servicedocs.marinetraffic.com/tag/Search-Vessel/ | `MARINETRAFFIC_API_KEY` |
| 8 | **VesselFinder** MasterData | paid | IMO | `TYPE` | https://api.vesselfinder.com/docs/masterdata.html | `VESSELFINDER_USERKEY` |

**Bukan sumber tipe:**  
`/data/comp/apps_devel/api-vessel/known_ships.json` (~40k) dan archive MarineTraffic — **tanpa field type**. Hanya boleh untuk melengkapi pasangan IMO↔MMSI↔name.

Implementasi GISIS/Equasis: session login + form POST (ASP.NET viewstate untuk GISIS). Rate-limit + cache agresif agar tidak spam.

### 4.5 Mapping → 4 kelas IBF

#### A. Kode AIS `ship_type` (api-vessel 0–9)

Sesuai [`../vessel_safety_score/config/vessel_class_map.json`](../vessel_safety_score/config/vessel_class_map.json):

| ship_type | Registered | vessel_class | key | UI analog |
|-----------|------------|--------------|-----|-----------|
| 2 | Fishing | Nelayan | nelayan | Fishing |
| 9 | Pleasure Craft | Nelayan | nelayan | Fishing |
| 3 | Tugs & Special Craft | Tongkang | tongkang | Barge |
| 5 | Special Craft | Tongkang | tongkang | Barge |
| 6 | Passenger Vessel | Ferry | ferry | Passenger |
| 4 | High Speed Craft | Ferry | ferry | Passenger |
| 7 | Cargo Vessel | Kapal Besar | kapal_besar | Cargo |
| 8 | Tanker | Kapal Besar | kapal_besar | Cargo |
| 0 | Unspecified | *(bukan final — lanjut cascade)* | — | — |
| 1 | Navigation Aids | **exclude** dari tipe IBF | — | — |

#### B. Kode AIS detail 0–99 (Digitraffic / Waykite `ship_type`)

| Range / code | Map ke |
|--------------|--------|
| 30 | nelayan |
| 31–32 | tongkang (towing) |
| 36 | nelayan (sailing) |
| 37 | nelayan (pleasure) |
| 50–59 | tongkang (pilot/tug/tender/…) |
| 60–69 | ferry |
| 70–79 | kapal_besar |
| 80–89 | kapal_besar |
| 40–49 | ferry (HSC) |
| lainnya / 0 | unknown → lanjut cascade |

#### C. Waykite `ship_category`

| category | key |
|----------|-----|
| fishing | nelayan |
| passenger | ferry |
| cargo | kapal_besar |
| tanker | kapal_besar |
| service | tongkang |
| other | unknown |

#### D. Kamus string (GISIS / Equasis / MarineTraffic TYPE_NAME / VesselFinder TYPE)

Substring case-insensitive → key (cek berurutan, first match):

| Keywords (contoh) | key |
|-------------------|-----|
| fish, fishing, trawler, seiner | nelayan |
| yacht, pleasure, sailing | nelayan |
| ferry, passenger, ro-ro passenger, cruise | ferry |
| high speed, hsc, catamaran passenger | ferry |
| tug, barge, pontoon, dredger, supply, offshore, special | tongkang |
| cargo, bulk, container, general cargo, vehicle carrier | kapal_besar |
| tanker, lng, lpg, chemical, oil | kapal_besar |

Simpan kamus di `vessel_class_service/config/type_string_map.json` agar bisa diedit tanpa deploy ulang logika.

### 4.6 Cache & AIS watcher

Path: `/data/comp/apps_devel/inawisshipscore/vessel_resolve_cache/`

SQLite disarankan `resolve.db` dengan tabel minimal:

- `ais_latest(mmsi PK, imo, name, callsign, lon, lat, utc_time, ship_type, shipTypeRegistered, ais_stamp, updated_at)`
- `type_history(mmsi, ship_type, seen_at)` / agregat `type_last_known(mmsi PK, ship_type, source, updated_at)`
- `resolved_type(imo, mmsi, vessel_class_key, type_source, raw_type, updated_at)`

Watcher:

- Scan `/data/comp/apps_devel/api-vessel/data/parquet/YYYY/mm/dd/` untuk file baru (~5 menit).
- Upsert `ais_latest`; jika `ship_type` valid, update `type_last_known`.

### 4.7 Secrets

```text
vessel_class_service/secrets/providers.env          # GITIGNORED
vessel_class_service/secrets/providers.env.example  # di-commit
```

```bash
# Wajib diisi operator untuk enrich akurat
GISIS_USERNAME=
GISIS_PASSWORD=
EQUASIS_USERNAME=
EQUASIS_PASSWORD=

# Opsional berbayar
MARINETRAFFIC_API_KEY=
VESSELFINDER_USERKEY=

GISIS_BASE_URL=https://gisis.imo.org
IMO_LOGIN_URL=https://webaccounts.imo.org/
EQUASIS_BASE_URL=https://www.equasis.org/
```

Jangan commit kredensial nyata. Dokumentasikan di README cara mengisi.

### 4.8 Docker resolve service

```yaml
# ringkas — network ON (bukan none)
services:
  vessel-class-service:
    build: .
    ports: ["8088:8088"]
    env_file: [.env, secrets/providers.env]
    user: "${HOST_UID}:${HOST_GID}"
    volumes:
      - ${AIS_INPUT_ROOT}:/ais:ro
      - ${OUTPUT_ROOT}:/output
      - ./secrets:/app/secrets:ro
    command: ["uvicorn", "app.main:app", "--host", "0.0.0.0", "--port", "8088"]
```

```bash
AIS_INPUT_ROOT=/data/comp/apps_devel/api-vessel/data/parquet
OUTPUT_ROOT=/data/comp/apps_devel/inawisshipscore
HOST_UID=1001
HOST_GID=1001
```

---

## 5. Join resolve → safety score

Input: `(utc_time, lon, lat, vessel_class_key)` + path `safety_score.zarr` baserun aktif.

1. Buka zarr; pilih DataArray `vessel_class_key`.
2. `score_time = argmin_i |time[i] - utc_time|`.
3. Jika `|score_time - utc_time| > 90 menit` → `status=time_out_of_range` (tetap boleh return score dengan warning).
4. Bilinear sample di `(lon, lat)` pada slice `score_time` (nearest jika neighbor NaN).
5. Output: `safety_score` (float), `score = round(safety_score)` (int), `score_time`, `time_delta_minutes`, `baserun`.

**Makna kesinambungan:**

- **Tipe** → memilih layer (`nelayan`|`tongkang`|`ferry`|`kapal_besar`)
- **Timestamp kapal** → memilih jam forecast terdekat
- **Lat/lon** → memilih sel/interpolasi spasial

---

## 6. Struktur direktori (handoff agent)

```text
/home/opn/apps/inawisibf/
  rnd/
    vessel_safety_score_service_plan.md      # SPEK v2 (ini)
    vessel_safety_score_implementation_plan.md
  vessel_safety_score/                       # Rust worker (refactor v2)
    model.ipynb                              # riset — jangan hapus
    logit_models.pkl                         # legacy
    Cargo.toml
    src/ ...                                 # tanpa path produksi GeoJSON
    config/coefs.json
    Dockerfile
    docker-compose.yml
    .env.example
  vessel_class_service/                      # BARU
    app/
      main.py
      resolve.py
      ais_watcher.py
      join_score.py
      providers/
        gisis.py
        equasis.py
        itu_mars.py
        digitraffic.py
        waykite.py
        class_registers.py
        marinetraffic.py
        vesselfinder.py
    config/
      type_string_map.json
      ais_code_map.json
    secrets/
      providers.env.example
      providers.env                          # gitignore
    Dockerfile
    docker-compose.yml
    requirements.txt
    README.md
```

Output runtime:

```text
/data/comp/apps_devel/inawisshipscore/
  <baserun>/safety_score.zarr/
  <baserun>/metadata.json
  <baserun>/_SUCCESS
  latest/baserun.txt
  latest/status.json
  vessel_resolve_cache/resolve.db
```

---

## 7. Checklist agent eksekutor (urut)

1. Baca spek v2 ini penuh; jangan ikuti kontrak GeoJSON v1.
2. Refactor `vessel_safety_worker`: angin atmos, time dim jam-an, tulis hanya `safety_score.zarr`; matikan publish GeoJSON.
3. Dry-run baserun `202611181200` atau `202611190000`; verifikasi shape `(T,1200,2200)` × 4 var.
4. Scaffold `vessel_class_service/` + `providers.env.example` + mapping JSON.
5. Implement AIS watcher + `/v1/vessel/resolve` + cascade GISIS→Equasis→… .
6. Implement `/v1/vessel/safety` (join §5).
7. Isi `secrets/providers.env` di host (operator); uji satu IMO/MMSI nyata.
8. Update README kedua service; update viewer notebook jika perlu baca `safety_score.zarr` ber-time.

---

## 8. Keputusan dikunci

1. Output skor utama **hanya** `safety_score.zarr` (time×lat×lon×4 kelas).
2. Cadence **1 jam**; angin **atmos u10/v10**; spatial bilinear ke wave; temporal linear 3h→1h.
3. GeoJSON vessels/sebaran **bukan** kontrak v2.
4. Resolve API inti: **`utc_time`, `lat`, `lon`, `vessel_class`**.
5. Posisi/waktu dari AIS; tipe dari AIS/histori lalu cascade GISIS→Equasis→ITU→Digitraffic→Waykite→class→MT→VF.
6. `known_ships.json` lokal **bukan** sumber tipe.
7. Join: layer by class, nearest hour by utc_time (max gap 90 menit), bilinear by lon/lat.
8. Safety worker: Rust + Docker tanpa network. Resolve: FastAPI + Docker ber-network + secrets file.

---

## 9. Referensi path

| Peran | Path |
|-------|------|
| Spek ini | `/home/opn/apps/inawisibf/rnd/vessel_safety_score_service_plan.md` |
| Impl notes | `/home/opn/apps/inawisibf/rnd/vessel_safety_score_implementation_plan.md` |
| Safety crate | `/home/opn/apps/inawisibf/vessel_safety_score/` |
| Resolve service (baru) | `/home/opn/apps/inawisibf/vessel_class_service/` |
| OFS | `/data/raid0/zarr/ofs-latest` |
| AIS parquet | `/data/comp/apps_devel/api-vessel/data/parquet` |
| Output | `/data/comp/apps_devel/inawisshipscore` |
| Risk worker pola | `/home/opn/apps/marine-ibf/risk_score_service` |
