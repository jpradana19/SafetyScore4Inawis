from __future__ import annotations

import logging

import httpx

from app.mapping import TypeMapper
from app.providers.base import TypeHit

log = logging.getLogger("provider.waykite")


class WaykiteProvider:
    name = "waykite"

    def __init__(self, mapper: TypeMapper, timeout: float = 20.0) -> None:
        self.mapper = mapper
        self.timeout = timeout

    def lookup(
        self,
        *,
        imo: str | None,
        mmsi: str | None,
        callsign: str | None,
        name: str | None,
    ) -> TypeHit | None:
        _ = callsign, name
        q = None
        if imo:
            q = f"imo:{imo}"
        elif mmsi:
            q = f"mmsi:{mmsi}"
        if not q:
            return None
        url = f"https://waykite.com/api/vessels/{q}"
        try:
            with httpx.Client(timeout=self.timeout, follow_redirects=True) as client:
                r = client.get(url)
                if r.status_code == 404:
                    return None
                r.raise_for_status()
                data = r.json()
        except Exception as e:
            log.warning("waykite lookup failed: %s", e)
            return None

        if isinstance(data, list):
            data = data[0] if data else {}
        if not isinstance(data, dict):
            return None

        cat = data.get("ship_category") or data.get("category")
        key = self.mapper.map_waykite_category(str(cat) if cat else None)
        raw = cat
        if not key:
            st = data.get("ship_type")
            try:
                code = int(st) if st is not None else None
            except Exception:
                code = None
            key = self.mapper.map_ship_type_0_99(code)
            raw = st
        if not key:
            key = self.mapper.map_type_string(str(data.get("type") or data.get("ship_type_name") or ""))
            raw = data.get("type") or data.get("ship_type_name")
        if not key:
            return None
        return TypeHit(vessel_class_key=key, type_source="waykite", raw_type=None if raw is None else str(raw))
