from __future__ import annotations

from dataclasses import dataclass
from typing import Protocol


@dataclass
class TypeHit:
    vessel_class_key: str
    type_source: str
    raw_type: str | None = None


class TypeProvider(Protocol):
    name: str

    def lookup(
        self,
        *,
        imo: str | None,
        mmsi: str | None,
        callsign: str | None,
        name: str | None,
    ) -> TypeHit | None: ...
