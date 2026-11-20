from __future__ import annotations

import logging
import os

import httpx
from bs4 import BeautifulSoup

from app.mapping import TypeMapper
from app.providers.base import TypeHit

log = logging.getLogger("provider.gisis")


class GisisProvider:
    """GISIS Ship Particulars lookup via IMO web account session.

    Requires GISIS_USERNAME / GISIS_PASSWORD. Returns None if secrets missing or scrape fails.
    """

    name = "gisis"

    def __init__(self, mapper: TypeMapper, timeout: float = 30.0) -> None:
        self.mapper = mapper
        self.timeout = timeout
        self.username = os.getenv("GISIS_USERNAME", "").strip()
        self.password = os.getenv("GISIS_PASSWORD", "").strip()
        self.base = os.getenv("GISIS_BASE_URL", "https://gisis.imo.org").rstrip("/")
        self.login_url = os.getenv("IMO_LOGIN_URL", "https://webaccounts.imo.org/").rstrip("/") + "/"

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
        if not self.enabled():
            return None
        query = imo or mmsi or callsign or name
        if not query:
            return None
        try:
            with httpx.Client(timeout=self.timeout, follow_redirects=True) as client:
                # Login page (ASP.NET) — best-effort; GISIS may change markup.
                login = client.get(self.login_url)
                soup = BeautifulSoup(login.text, "lxml")
                payload = {
                    tag.get("name"): tag.get("value") or ""
                    for tag in soup.select("input[type=hidden]")
                    if tag.get("name")
                }
                # Common field names — may need operator tuning
                payload.update(
                    {
                        "UserName": self.username,
                        "Password": self.password,
                        "username": self.username,
                        "password": self.password,
                    }
                )
                client.post(self.login_url, data=payload)

                search_url = f"{self.base}/Public/SHIPS/Default.aspx"
                page = client.get(search_url)
                soup = BeautifulSoup(page.text, "lxml")
                form = {
                    tag.get("name"): tag.get("value") or ""
                    for tag in soup.select("input[type=hidden]")
                    if tag.get("name")
                }
                # Heuristic search fields
                for key in list(form.keys()):
                    pass
                form["ctl00$MainContent$txtIMO"] = imo or ""
                form["ctl00$MainContent$txtMMSI"] = mmsi or ""
                form["ctl00$MainContent$txtCallSign"] = callsign or ""
                form["ctl00$MainContent$txtName"] = name or ""
                form["ctl00$MainContent$btnSearch"] = "Search"
                res = client.post(search_url, data=form)
                text = BeautifulSoup(res.text, "lxml").get_text(" ", strip=True)
                key = self.mapper.map_type_string(text)
                if not key:
                    return None
                return TypeHit(vessel_class_key=key, type_source="gisis", raw_type=query)
        except Exception as e:
            log.warning("GISIS lookup failed: %s", e)
            return None
