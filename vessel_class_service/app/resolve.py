from __future__ import annotations

from datetime import datetime, timezone
from typing import Any

from app.db import ResolveDb
from app.mapping import TypeMapper
from app.providers.base import TypeHit
from app.providers.digitraffic import DigitrafficProvider
from app.providers.equasis import EquasisProvider
from app.providers.gisis import GisisProvider
from app.providers.stubs import ClassRegistersProvider, ItuMarsProvider
from app.providers.waykite import WaykiteProvider


def build_providers(mapper: TypeMapper) -> list[Any]:
    # MarineTraffic / VesselFinder sengaja tidak di-cascade (butuh akun berbayar).
    return [
        GisisProvider(mapper),
        EquasisProvider(mapper),
        ItuMarsProvider(mapper),
        DigitrafficProvider(mapper),
        WaykiteProvider(mapper),
        ClassRegistersProvider(mapper),
    ]


def resolve_vessel(
    db: ResolveDb,
    mapper: TypeMapper,
    providers: list[Any],
    *,
    imo: str | None = None,
    mmsi: str | None = None,
    callsign: str | None = None,
    name: str | None = None,
) -> dict[str, Any]:
    query = {"imo": imo, "mmsi": mmsi, "callsign": callsign, "name": name}
    now = datetime.now(timezone.utc).astimezone().isoformat()

    ais = db.find_ais(imo=imo, mmsi=mmsi, callsign=callsign, name=name)
    if ais is None:
        # Try external type only (no position)
        hit = _cascade_external(providers, imo=imo, mmsi=mmsi, callsign=callsign, name=name)
        if hit:
            return {
                "query": query,
                "utc_time": None,
                "lon": None,
                "lat": None,
                "vessel_class": mapper.label(hit.vessel_class_key),
                "vessel_class_key": hit.vessel_class_key,
                "ship_type_raw": None,
                "shipTypeRegistered": None,
                "type_source": hit.type_source,
                "position_source": None,
                "status": "not_found_in_ais",
                "name": name,
                "mmsi": mmsi,
                "imo": imo,
                "callSign": callsign,
                "updated_at": now,
            }
        return {
            "query": query,
            "utc_time": None,
            "lon": None,
            "lat": None,
            "vessel_class": None,
            "vessel_class_key": None,
            "ship_type_raw": None,
            "shipTypeRegistered": None,
            "type_source": "null",
            "position_source": None,
            "status": "not_found_in_ais",
            "name": name,
            "mmsi": mmsi,
            "imo": imo,
            "callSign": callsign,
            "updated_at": now,
        }

    ship_type = ais.get("ship_type")
    key = None
    type_source = "null"
    status = "ok"

    key, disp = mapper.map_ship_type_0_9(ship_type)
    if disp == "mapped" and key:
        type_source = "ais"
    elif disp == "exclude":
        key = None
        type_source = "null"
        status = "type_unknown"
    else:
        # history
        hist = db.get_type_history(str(ais.get("mmsi")))
        if hist is not None:
            key2, disp2 = mapper.map_ship_type_0_9(hist)
            if disp2 == "mapped" and key2:
                key = key2
                type_source = "ais_history"
        if key is None:
            hit = _cascade_external(
                providers,
                imo=ais.get("imo") or imo,
                mmsi=ais.get("mmsi") or mmsi,
                callsign=ais.get("callsign") or callsign,
                name=ais.get("name") or name,
            )
            if hit:
                key = hit.vessel_class_key
                type_source = hit.type_source
                status = "ok_type_external"
                db.save_resolved(
                    imo=ais.get("imo"),
                    mmsi=ais.get("mmsi"),
                    vessel_class_key=key,
                    type_source=type_source,
                    raw_type=hit.raw_type,
                    updated_at=now,
                )
            else:
                status = "type_unknown"

    return {
        "query": query,
        "utc_time": ais.get("utc_time"),
        "lon": ais.get("lon"),
        "lat": ais.get("lat"),
        "vessel_class": mapper.label(key) if key else None,
        "vessel_class_key": key,
        "ship_type_raw": ship_type,
        "shipTypeRegistered": ais.get("shipTypeRegistered"),
        "type_source": type_source,
        "position_source": "ais",
        "status": status,
        "name": ais.get("name"),
        "mmsi": ais.get("mmsi"),
        "imo": ais.get("imo"),
        "callSign": ais.get("callsign"),
        "updated_at": now,
        "ais_stamp": ais.get("ais_stamp"),
    }


def _cascade_external(
    providers: list[Any],
    *,
    imo: str | None,
    mmsi: str | None,
    callsign: str | None,
    name: str | None,
) -> TypeHit | None:
    for p in providers:
        try:
            hit = p.lookup(imo=imo, mmsi=mmsi, callsign=callsign, name=name)
        except Exception:
            hit = None
        if hit is not None:
            return hit
    return None
