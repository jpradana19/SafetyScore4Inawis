# Investigation: Safety Score & Weather Risk Zarr Generation

Technical investigation of how product Zarrs are produced from OFS input, the logit formula behind them, and how output layout compares to input.

Related: [glosarium_safety_weather_risk.md](glosarium_safety_weather_risk.md), [../README.md](../README.md), [../vessel_safety_score/](../vessel_safety_score/), [../vessel_weather_risk/](../vessel_weather_risk/).

---

## 1. Scope

| Question | Finding |
|----------|---------|
| What is computed? | Per-class marine weather hazard from wind, wave, current |
| Shared core? | Yes — one logistic risk probability \(P\) |
| Products? | Hourly `safety_score.zarr` (float) and daily `risk.zarr` (uint8) |
| Grid? | Wave-model grid; atmos regridded onto it |

Classes: **nelayan**, **tongkang**, **ferry**, **kapal_besar**.

---

## 2. Formula

### 2.1 Logit risk probability

For each vessel class and valid grid cell:

\[
z = \beta_0 + \beta_1 X_{\text{angin}} + \beta_2 X_{\text{hs}} + \beta_3 X_{\text{arus}}
\]

\[
P = \frac{1}{1 + e^{-z}} \in [0, 1]
\]

Code: `vessel_safety_score/src/score.rs` (`safety_score`), `vessel_weather_risk/src/score.rs` (`risk_probability`).

### 2.2 Safety Score

\[
S = (1 - P) \times 100 \quad \text{(float32, typically 0–100)}
\]

Pipeline metadata stores this as:

`S=(1-sigmoid(b0+b1*angin+b2*hs+b3*arus))*100`

### 2.3 Predictors and units

| Symbol | Physical meaning | Unit in model | Source |
|--------|------------------|---------------|--------|
| \(X_{\text{angin}}\) | \(\sqrt{u_{10}^2 + v_{10}^2}\) | knot | `atmos.zarr` u10/v10 × `ms_to_knot` (1.94384) |
| \(X_{\text{hs}}\) | Significant wave height | m | `wave.zarr` hs |
| \(X_{\text{arus}}\) | \(\sqrt{u^2 + v^2}\) at surface | cm/s | `flow.zarr` u, v @ depth=0 |

Invalid cells (NaN / wave fill_value / missing wind or current) are skipped → NaN in safety, uint8 `0` in risk.

### 2.4 Coefficients (`coefs.json`, version `notebook-2024-02-09`)

Fitted via logistic regression (`statsmodels`) on BMKG/CMA-style thresholds and survey data (`vessel_safety_score/model.ipynb`).

| Class | \(\beta_0\) (const) | angin | gelombang | arus |
|-------|--------------------:|------:|----------:|-----:|
| nelayan | −7.2818 | 0.2851 | 2.9762 | 0.0425 |
| tongkang | −7.4916 | 0.2564 | 2.7330 | 0.0432 |
| ferry | −8.5064 | 0.2840 | 2.1571 | 0.0320 |
| kapal_besar | −7.4801 | 0.1453 | 1.1492 | 0.0284 |

Wave height has the strongest weight for small craft; large vessels are least sensitive.

### 2.5 Weather Risk levels (EALD)

Same \(P\), then cutpoints from `vessel_weather_risk/config/cutpoints.json` (`EALD-BMKG-2026`):

| Condition | Level | uint8 | ≈ Safety Score |
|-----------|-------|------:|----------------|
| no valid data | Nodata | 0 | — |
| \(P < 0.30\) | Low | 2 | \(S > 70\) |
| \(0.30 \le P < 0.60\) | Moderate | 3 | \(40 \le S \le 70\) |
| \(P \ge 0.60\) | High | 4 | \(S \le 40\) |

Cutpoints are shared across classes; class differences come only from \(\beta\).

**Daily aggregation:** hourly levels bucketed into UTC calendar days \([00:00, 24:00)\). Per pixel/class: `max` of non-nodata hours. Slice stamped at **00:00 UTC**. Partial edge days still aggregate available hours.

BMKG advisory anchors (wind / Hs) used to shape High risk, not applied as separate if-then rules in the writers:

| Class | Wind | Hs |
|-------|-----:|---:|
| nelayan | > 15 kt | > 1.25 m |
| tongkang | > 16 kt | > 1.50 m |
| ferry | > 21 kt | > 2.50 m |
| kapal_besar | > 27 kt | > 4.00 m |

---

## 3. Generation pipeline

```text
OFS /data/raid0/zarr/ofs-latest/<baserun>/
  wave.zarr + flow.zarr + atmos.zarr
        │
        ├─► vessel_safety_worker
        │     align atmos→wave (time linear + bilinear regrid)
        │     compute S per hour × 4 classes
        │     ──► inawisshipscore/<baserun>/safety_score.zarr
        │
        └─► vessel_weather_risk_worker
              same metocean prep → P → EALD uint8 per hour
              daily max UTC
              ──► vessel_weather_risk/<baserun>/risk.zarr
```

### 3.1 Shared prep (per wave hour)

1. Discover complete baserun (`wave` chunks + usable `flow`/`atmos`).
2. Bracket atmos times; linearly interpolate u10/v10 to wave hour.
3. Bilinear regrid atmos → wave lat/lon.
4. Wind speed (m/s) → knot; current speed from surface u,v.
5. Read `hs` and surface current for that hour.
6. Apply class coefficients.

### 3.2 Publish contract

| Product | Staging | Final | Sidecars |
|---------|---------|-------|----------|
| Safety | `safety_score.zarr.staging` | `safety_score.zarr` | `metadata.json`, `_SUCCESS` |
| Risk | `risk.zarr.staging` | `risk.zarr` | `risk_manifest.json`, `_SUCCESS` |

Both update `latest/baserun.txt` (+ status JSON). Workers write only under their product root; OFS is read-only. Optional shared `--io-lock` avoids concurrent decode/GC.

### 3.3 How to generate

```bash
# Safety (hourly)
./vessel_safety_score/target/release/vessel_safety_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/raid0/zarr/inawisshipscore \
  --config-dir vessel_safety_score/config \
  --baserun 202611301200 --once

# Weather risk (daily)
./vessel_weather_risk/target/release/vessel_weather_risk_worker \
  --input-root /data/raid0/zarr/ofs-latest \
  --output-root /data/raid0/zarr/vessel_weather_risk \
  --config-dir vessel_weather_risk/config \
  --baserun 202611301200 --once
```

Or watch mode via root `docker compose up -d`.

---

## 4. Input vs output format

### 4.1 Comparison table

| Aspect | Input (OFS) | `safety_score.zarr` | `risk.zarr` |
|--------|-------------|---------------------|-------------|
| Root | `ofs-latest/<baserun>/` | `inawisshipscore/<baserun>/` | `vessel_weather_risk/<baserun>/` |
| Groups | 3 (`wave`, `flow`, `atmos`) | 1 | 1 |
| Semantics | Raw metocean | Continuous safety 0–100 | Categorical risk |
| Time | Wave hourly; atmos often 3h | Wave hourly length | UTC day 00:00 only |
| Space | Wave = reference; atmos coarser | Wave lat/lon | Wave lat/lon |
| Data vars | hs; u,v (+depth); u10,v10 | `nelayan`, `tongkang`, `ferry`, `kapal_besar` | `risk_nelayan`, `risk_tongkang`, `risk_ferry`, `risk_kapalbesar` |
| Dtype | float (model) | float32 | uint8 |
| Missing | fill / NaN | NaN | 0 |
| Chunks (products) | OFS-native | `[1, ≤200, ≤200]` | `[1, ≤200, ≤200]` |

### 4.2 Input tree

```text
ofs-latest/<YYYYMMDDHHMM>/
  wave.zarr/
    hs/              [time, lat, lon]
    time/, lat/, lon/
  flow.zarr/
    u/, v/           [time, depth, lat, lon]   # depth=0 used
    depth/, time/, lat/, lon/
  atmos.zarr/
    u10/, v10/       [time, lat, lon]          # own grid
    time/, lat/, lon/
```

Wave defines product spatial resolution and hourly forecast length (often ~241 steps).

### 4.3 Output trees

```text
inawisshipscore/<baserun>/
  safety_score.zarr/
    nelayan|tongkang|ferry|kapal_besar   # float32 [time, lat, lon]
    time/   # int32 hours since 1970-01-01
    lat/, lon/  # float64, copied from wave
  metadata.json
  _SUCCESS

vessel_weather_risk/<baserun>/
  risk.zarr/
    risk_nelayan|risk_tongkang|risk_ferry|risk_kapalbesar  # uint8
    time/   # day starts only (00:00 UTC)
    lat/, lon/
  risk_manifest.json
  _SUCCESS
```

### 4.4 What is preserved vs transformed

**Preserved**

- Wave `lat` / `lon`
- Baserun id
- Time reference (hours since 1970-01-01 UTC)
- Hourly wave cadence for safety

**Transformed / dropped**

- Raw fields → derived score or level only
- Atmos native grid → discarded after regrid
- Flow `depth` → discarded (surface only)
- Three input Zarrs → one product Zarr each
- Risk: hourly → daily max; continuous \(P\) → discrete uint8
- Array names: risk uses `risk_*` prefix (`kapal_besar` → `risk_kapalbesar`)

---

## 5. Mental model

\[
\text{OFS metocean}
\xrightarrow{\text{regrid + units}}
(X_{\text{angin}}, X_{\text{hs}}, X_{\text{arus}})
\xrightarrow{\text{logit }P}
\begin{cases}
S=(1-P)\times 100 & \rightarrow \texttt{safety\_score.zarr}\ (\text{hourly float}) \\
\text{EALD}(P)\xrightarrow{\max_{\text{UTC day}}} & \rightarrow \texttt{risk.zarr}\ (\text{daily uint8})
\end{cases}
\]

---

## 6. Limitations (investigation notes)

- Only wind, Hs, and current enter the score; vessel length, cargo, and crew are out of scope.
- Coefficients are fixed from the notebook fit; not recalibrated per region with incident data.
- Daily risk can look “worse” than a given hour because of `max` aggregation — use safety score for hourly detail.
- Local coastal / strait conditions may differ from the wave grid.
- Product is planning support, not a sailing permit or substitute for official BMKG warnings.

---

## 7. Source map

| Topic | Location |
|-------|----------|
| Formula (safety) | `vessel_safety_score/src/score.rs` |
| Formula (risk \(P\)) | `vessel_weather_risk/src/score.rs` |
| EALD mapping | `vessel_weather_risk/src/risk_level.rs` |
| Daily max | `vessel_weather_risk/src/daily_agg.rs` |
| Safety Zarr writer | `vessel_safety_score/src/grid_cache.rs` |
| Risk Zarr writer | `vessel_weather_risk/src/publish.rs` |
| Coefs | `vessel_safety_score/config/coefs.json`, `vessel_weather_risk/config/coefs.json` |
| Cutpoints | `vessel_weather_risk/config/cutpoints.json` |
| Model origin | `vessel_safety_score/model.ipynb` |
| Public glossary | `glossary/glosarium_safety_weather_risk.md` |
