from __future__ import annotations

import logging
import os

import httpx
from bs4 import BeautifulSoup

from app.mapping import TypeMapper
from app.providers.base import TypeHit

log = logging.getLogger("provider.equasis")


class EquasisProvider:
    name = "equasis"

    def __init__(self, mapper: TypeMapper, timeout: float = 30.0) -> None:
        self.mapper = mapper
        self.timeout = timeout
        self.username = os.getenv("EQUASIS_USERNAME", "").strip()
        self.password = os.getenv("EQUASIS_PASSWORD", "").strip()
        self.base = os.getenv("EQUASIS_BASE_URL", "https://www.equasis.org").rstrip("/")

    def enabled(self) -> bool:
        return bool(self.username and self.password)

    def lookup(
        self,
        *,
        imo: str | None,
        mmsi: str | None,
        callsign: str | None,
        name: str | None,
    ) -> TypeHit | None:
        _ = mmsi, callsign, name
        if not self.enabled() or not imo:
            return None
        try:
            with httpx.Client(timeout=self.timeout, follow_redirects=True) as client:
                home = client.get(f"{self.base}/EquasisWeb/authen/HomePage")
                soup = BeautifulSoup(home.text, "lxml")
                form = {
                    tag.get("name"): tag.get("value") or ""
                    for tag in soup.select("input")
                    if tag.get("name")
                }
                form["j_email"] = self.username
                form["j_password"] = self.password
                client.post(f"{self.base}/EquasisWeb/authen/HomePage", data=form)
                search = client.post(
                    f"{self.base}/EquasisWeb/restricted/SearchResults",
                    data={"P_PAGE": "1", "P_IMO": imo},
                )
                text = BeautifulSoup(search.text, "lxml").get_text(" ", strip=True)
                key = self.mapper.map_type_string(text)
                if not key:
                    return None
                return TypeHit(vessel_class_key=key, type_source="equasis", raw_type=imo)
        except Exception as e:
            log.warning("Equasis lookup failed: %s", e)
            return None
