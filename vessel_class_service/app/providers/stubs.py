from __future__ import annotations

import logging

import httpx

from app.mapping import TypeMapper
from app.providers.base import TypeHit

log = logging.getLogger("provider.stubs")


class ItuMarsProvider:
    name = "itu_mars"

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
        # Public list UI; best-effort GET — often needs interactive search.
        q = mmsi or callsign or name or imo
        if not q:
            return None
        try:
            url = "https://www.itu.int/mmsapp/ShipStation/list"
            with httpx.Client(timeout=self.timeout, follow_redirects=True) as client:
                r = client.get(url, params={"Search": q})
                if r.status_code >= 400:
                    return None
                key = self.mapper.map_type_string(r.text)
                if not key:
                    return None
                return TypeHit(vessel_class_key=key, type_source="itu_mars", raw_type=q)
        except Exception as e:
            log.debug("ITU MARS skip: %s", e)
            return None


class ClassRegistersProvider:
    name = "class_registers"

    def __init__(self, mapper: TypeMapper) -> None:
        self.mapper = mapper

    def lookup(
        self,
        *,
        imo: str | None,
        mmsi: str | None,
        callsign: str | None,
        name: str | None,
    ) -> TypeHit | None:
        _ = imo, mmsi, callsign, name, self.mapper
        # Placeholder: society websites vary; enable when scrapers are tuned.
        return None

