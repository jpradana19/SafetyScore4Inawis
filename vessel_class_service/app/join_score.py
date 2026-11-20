from __future__ import annotations

from datetime import datetime, timezone
from pathlib import Path
from typing import Any

import numpy as np
import zarr


def read_active_baserun(output_root: Path, baserun: str | None = None) -> str:
    if baserun:
        return baserun
    p = output_root / "latest" / "baserun.txt"
    text = p.read_text().strip()
    if not text:
        raise FileNotFoundError(f"empty {p}")
    return text


def _parse_utc(value: str) -> datetime:
    v = value.strip()
    # Normalize trailing Z / colon in offset for strptime %z
    norm = v.replace("Z", "+00:00")
    if len(norm) >= 6 and norm[-3] == ":" and (norm[-6] in "+-"):
        # +07:00 -> +0700
        norm_z = norm[:-3] + norm[-2:]
    else:
        norm_z = norm
    for candidate, fmt in (
        (norm_z, "%d-%m-%Y %H:%M:%S %z"),
        (norm_z, "%Y-%m-%dT%H:%M:%S%z"),
        (norm_z, "%Y-%m-%dT%H:%M:%S.%f%z"),
        (norm_z, "%Y-%m-%d %H:%M:%S%z"),
    ):
        try:
            return datetime.strptime(candidate, fmt)
        except Exception:
            continue
    try:
        return datetime.fromisoformat(norm)
    except Exception as e:
        raise ValueError(f"cannot parse utc_time `{value}`") from e


def _bilinear(grid: np.ndarray, lat: np.ndarray, lon: np.ndarray, y: float, x: float) -> float | None:
    if y < lat[0] or y > lat[-1] or x < lon[0] or x > lon[-1]:
        return None
    i1 = int(np.searchsorted(lat, y, side="left"))
    j1 = int(np.searchsorted(lon, x, side="left"))
    i1 = max(1, min(i1, len(lat) - 1))
    j1 = max(1, min(j1, len(lon) - 1))
    i0, j0 = i1 - 1, j1 - 1
    ty = 0.0 if abs(lat[i1] - lat[i0]) < 1e-12 else (y - lat[i0]) / (lat[i1] - lat[i0])
    tx = 0.0 if abs(lon[j1] - lon[j0]) < 1e-12 else (x - lon[j0]) / (lon[j1] - lon[j0])
    vals = [
        (grid[i0, j0], (1 - ty) * (1 - tx)),
        (grid[i0, j1], (1 - ty) * tx),
        (grid[i1, j0], ty * (1 - tx)),
        (grid[i1, j1], ty * tx),
    ]
    if any(np.isnan(v) for v, _ in vals):
        best = None
        best_d = 1e99
        for (ii, jj) in [(i0, j0), (i0, j1), (i1, j0), (i1, j1)]:
            vv = grid[ii, jj]
            if np.isnan(vv):
                continue
            d = (lat[ii] - y) ** 2 + (lon[jj] - x) ** 2
            if d < best_d:
                best_d = d
                best = float(vv)
        return best
    a = float(vals[0][0]) * (1 - tx) + float(vals[1][0]) * tx
    b = float(vals[2][0]) * (1 - tx) + float(vals[3][0]) * tx
    return float(a * (1 - ty) + b * ty)


def join_safety_score(
    output_root: Path,
    *,
    utc_time: str,
    lon: float,
    lat: float,
    vessel_class_key: str,
    baserun: str | None = None,
) -> dict[str, Any]:
    b = read_active_baserun(output_root, baserun)
    zpath = output_root / b / "safety_score.zarr"
    if not zpath.is_dir():
        raise FileNotFoundError(f"missing {zpath}")

    root = zarr.open(str(zpath), mode="r")
    if vessel_class_key not in root:
        raise KeyError(f"unknown vessel_class_key `{vessel_class_key}`")

    time = np.array(root["time"][:], dtype=np.float64)
    # time is hours since 1970
    lat_a = np.array(root["lat"][:], dtype=np.float64)
    lon_a = np.array(root["lon"][:], dtype=np.float64)
    arr = root[vessel_class_key]

    dt = _parse_utc(utc_time)
    target_hours = dt.astimezone(timezone.utc).timestamp() / 3600.0
    idx = int(np.argmin(np.abs(time - target_hours)))
    score_hours = float(time[idx])
    score_dt = datetime.fromtimestamp(score_hours * 3600.0, tz=timezone.utc)
    delta_min = abs((score_dt - dt.astimezone(timezone.utc)).total_seconds()) / 60.0

    grid = np.array(arr[idx, :, :], dtype=np.float32)
    val = _bilinear(grid, lat_a, lon_a, float(lat), float(lon))

    status = "ok"
    if delta_min > 90:
        status = "time_out_of_range"
    if val is None or (isinstance(val, float) and np.isnan(val)):
        status = "out_of_domain_or_land"
        val = None

    return {
        "safety_score": None if val is None else float(val),
        "score": None if val is None else int(round(float(val))),
        "score_time": score_dt.isoformat().replace("+00:00", "Z"),
        "time_delta_minutes": round(delta_min, 2),
        "baserun": b,
        "status": status,
        "vessel_class_key": vessel_class_key,
    }
