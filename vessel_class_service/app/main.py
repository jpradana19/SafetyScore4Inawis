from __future__ import annotations

import asyncio
import logging
import os
from contextlib import asynccontextmanager
from pathlib import Path

from dotenv import load_dotenv
from fastapi import FastAPI, HTTPException, Query

from app.ais_watcher import sync_latest
from app.db import ResolveDb
from app.join_score import join_safety_score
from app.mapping import TypeMapper
from app.resolve import build_providers, resolve_vessel

logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s %(message)s")
log = logging.getLogger("vessel_class_service")

ROOT = Path(__file__).resolve().parents[1]
load_dotenv(ROOT / ".env")
load_dotenv(ROOT / "secrets" / "providers.env")

AIS_ROOT = Path(os.getenv("AIS_INPUT_ROOT", "/ais"))
OUTPUT_ROOT = Path(os.getenv("OUTPUT_ROOT", "/output"))
CONFIG_DIR = ROOT / "config"
POLL_SECS = int(os.getenv("AIS_POLL_SECS", "60"))

db: ResolveDb | None = None
mapper: TypeMapper | None = None
providers = []
_watcher_task: asyncio.Task | None = None


async def _watch_loop() -> None:
    assert db is not None and mapper is not None
    while True:
        try:
            await asyncio.to_thread(sync_latest, db, mapper, AIS_ROOT)
        except Exception as e:
            log.exception("AIS watcher error: %s", e)
        await asyncio.sleep(POLL_SECS)


@asynccontextmanager
async def lifespan(app: FastAPI):
    global db, mapper, providers, _watcher_task
    cache_dir = OUTPUT_ROOT / "vessel_resolve_cache"
    db = ResolveDb(cache_dir / "resolve.db")
    mapper = TypeMapper(CONFIG_DIR)
    providers = build_providers(mapper)
    # Prime AIS once at startup
    try:
        sync_latest(db, mapper, AIS_ROOT)
    except Exception as e:
        log.warning("initial AIS sync failed: %s", e)
    _watcher_task = asyncio.create_task(_watch_loop())
    log.info("vessel_class_service ready ais=%s output=%s", AIS_ROOT, OUTPUT_ROOT)
    yield
    if _watcher_task:
        _watcher_task.cancel()
    if db:
        db.close()


app = FastAPI(title="Vessel Class Service", version="0.1.0", lifespan=lifespan)


@app.get("/healthz")
def healthz():
    return {"ok": True}


@app.get("/v1/vessel/resolve")
def api_resolve(
    imo: str | None = Query(None),
    mmsi: str | None = Query(None),
    callsign: str | None = Query(None),
    name: str | None = Query(None),
):
    if not any([imo, mmsi, callsign, name]):
        raise HTTPException(400, "one of imo/mmsi/callsign/name is required")
    assert db is not None and mapper is not None
    return resolve_vessel(
        db,
        mapper,
        providers,
        imo=imo,
        mmsi=mmsi,
        callsign=callsign,
        name=name,
    )


@app.get("/v1/vessel/safety")
def api_safety(
    imo: str | None = Query(None),
    mmsi: str | None = Query(None),
    callsign: str | None = Query(None),
    name: str | None = Query(None),
    baserun: str | None = Query(None),
):
    if not any([imo, mmsi, callsign, name]):
        raise HTTPException(400, "one of imo/mmsi/callsign/name is required")
    assert db is not None and mapper is not None
    resolved = resolve_vessel(
        db,
        mapper,
        providers,
        imo=imo,
        mmsi=mmsi,
        callsign=callsign,
        name=name,
    )
    out = dict(resolved)
    if resolved.get("lat") is None or resolved.get("lon") is None or not resolved.get("utc_time"):
        out["safety_score"] = None
        out["score"] = None
        out["status"] = resolved.get("status") or "not_found_in_ais"
        return out
    if not resolved.get("vessel_class_key"):
        out["safety_score"] = None
        out["score"] = None
        out["status"] = "type_unknown"
        return out
    try:
        joined = join_safety_score(
            OUTPUT_ROOT,
            utc_time=str(resolved["utc_time"]),
            lon=float(resolved["lon"]),
            lat=float(resolved["lat"]),
            vessel_class_key=str(resolved["vessel_class_key"]),
            baserun=baserun,
        )
        out.update(joined)
    except Exception as e:
        raise HTTPException(500, f"join safety failed: {e}") from e
    return out
