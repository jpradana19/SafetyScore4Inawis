from __future__ import annotations

import logging
from datetime import datetime, timezone
from pathlib import Path

import pandas as pd

from app.db import ResolveDb
from app.mapping import TypeMapper

log = logging.getLogger("ais_watcher")


def discover_parquet_files(ais_root: Path) -> list[Path]:
    if not ais_root.is_dir():
        return []
    files = sorted(ais_root.rglob("*.parquet"))
    return files


def stamp_from_path(path: Path) -> str:
    stem = path.stem
    if len(stem) == 12 and stem.isdigit():
        return stem
    return stem


def ingest_parquet(db: ResolveDb, mapper: TypeMapper, path: Path) -> int:
    stamp = stamp_from_path(path)
    df = pd.read_parquet(
        path,
        columns=[
            "lon",
            "lat",
            "name",
            "mmsi",
            "callSign",
            "imo",
            "ship_type",
            "shipTypeRegistered",
            "utc_time",
            "source",
        ],
    )
    now = datetime.now(timezone.utc).astimezone().isoformat()
    n = 0
    for row in df.itertuples(index=False):
        mmsi = None if pd.isna(row.mmsi) else str(row.mmsi)
        if not mmsi:
            continue
        ship_type = None
        if not pd.isna(row.ship_type):
            ship_type = int(row.ship_type)
        rec = {
            "mmsi": mmsi,
            "imo": None if pd.isna(row.imo) else str(row.imo),
            "name": None if pd.isna(row.name) else str(row.name),
            "callsign": None if pd.isna(row.callSign) else str(row.callSign),
            "lon": None if pd.isna(row.lon) else float(row.lon),
            "lat": None if pd.isna(row.lat) else float(row.lat),
            "utc_time": None if pd.isna(row.utc_time) else str(row.utc_time),
            "ship_type": ship_type,
            "shipTypeRegistered": None
            if pd.isna(row.shipTypeRegistered)
            else str(row.shipTypeRegistered),
            "ais_stamp": stamp,
            "source": None if pd.isna(row.source) else str(row.source),
            "updated_at": now,
        }
        db.upsert_ais(rec)
        if ship_type is not None:
            key, disp = mapper.map_ship_type_0_9(ship_type)
            if disp == "mapped" and key:
                db.set_type_last_known(mmsi, ship_type, "ais", now)
        n += 1
    db.commit()
    return n


def sync_latest(db: ResolveDb, mapper: TypeMapper, ais_root: Path) -> str | None:
    files = discover_parquet_files(ais_root)
    if not files:
        return None
    latest = max(files, key=lambda p: stamp_from_path(p))
    stamp = stamp_from_path(latest)
    prev = db.get_watcher_value("last_ais_stamp")
    if prev == stamp:
        return stamp
    log.info("ingest AIS %s (%s)", stamp, latest)
    n = ingest_parquet(db, mapper, latest)
    db.set_watcher_value("last_ais_stamp", stamp)
    log.info("ingested %s rows from %s", n, stamp)
    return stamp
