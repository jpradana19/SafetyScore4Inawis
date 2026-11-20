from __future__ import annotations

import logging

import httpx

from app.mapping import TypeMapper
from app.providers.base import TypeHit

log = logging.getLogger("provider.digitraffic")
URL = "https://meri.digitraffic.fi/api/ais/v1/vessels"


class DigitrafficProvider:
    name = "digitraffic"

    def __init__(self, mapper: TypeMapper, timeout: float = 20.0) -> None:
        self.mapper = mapper
        self.timeout = timeout
        self._cache: dict[str, int] | None = None

    def _ensure_cache(self) -> dict[str, int]:
        if self._cache is not None:
            return self._cache
        try:
            with httpx.Client(timeout=self.timeout) as client:
                r = client.get(URL)
                r.raise_for_status()
                data = r.json()
        except Exception as e:
            log.warning("digitraffic fetch failed: %s", e)
            self._cache = {}
            return self._cache
        cache: dict[str, int] = {}
        for v in data if isinstance(data, list) else []:
            mmsi = str(v.get("mmsi") or "")
            t = v.get("shipType") or v.get("type")
            if mmsi and t is not None:
                try:
                    cache[mmsi] = int(t)
                except Exception:
                    pass
        self._cache = cache
        return cache

    def lookup(
        self,
        *,
        imo: str | None,
        mmsi: str | None,
        callsign: str | None,
        name: str | None,
    ) -> TypeHit | None:
        _ = imo, callsign, name
        if not mmsi:
            return None
        cache = self._ensure_cache()
        code = cache.get(mmsi)
        key = self.mapper.map_ship_type_0_99(code)
        if not key:
            return None
        return TypeHit(vessel_class_key=key, type_source="digitraffic", raw_type=str(code))
