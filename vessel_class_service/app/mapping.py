from __future__ import annotations

import json
from pathlib import Path
from typing import Any

LABELS = {
    "nelayan": "Nelayan",
    "tongkang": "Tongkang",
    "ferry": "Ferry",
    "kapal_besar": "Kapal Besar",
}


class TypeMapper:
    def __init__(self, config_dir: Path) -> None:
        ais = json.loads((config_dir / "ais_code_map.json").read_text())
        strings = json.loads((config_dir / "type_string_map.json").read_text())
        self.ship_type_0_9: dict[int, str] = {
            int(k): v for k, v in ais.get("ship_type_0_9", {}).items()
        }
        self.exclude = set(int(x) for x in ais.get("exclude_0_9", []))
        self.continue_cascade = set(int(x) for x in ais.get("continue_cascade_0_9", []))
        self.exact_0_99: dict[int, str] = {
            int(k): v
            for k, v in ais.get("ship_type_0_99", {}).items()
            if k != "ranges"
        }
        self.ranges_0_99 = ais.get("ship_type_0_99", {}).get("ranges", [])
        self.waykite_category = ais.get("waykite_category", {})
        self.labels = ais.get("labels", LABELS)
        self.string_rules = strings.get("rules", [])

    def label(self, key: str) -> str:
        return self.labels.get(key, key)

    def map_ship_type_0_9(self, code: int | None) -> tuple[str | None, str]:
        """Return (key|None, disposition) where disposition is mapped|exclude|cascade|unknown."""
        if code is None:
            return None, "cascade"
        if code in self.exclude:
            return None, "exclude"
        if code in self.continue_cascade:
            return None, "cascade"
        key = self.ship_type_0_9.get(code)
        if key:
            return key, "mapped"
        return None, "cascade"

    def map_ship_type_0_99(self, code: int | None) -> str | None:
        if code is None:
            return None
        if code in self.exact_0_99:
            return self.exact_0_99[code]
        for r in self.ranges_0_99:
            if r["lo"] <= code <= r["hi"]:
                return r["key"]
        return None

    def map_waykite_category(self, category: str | None) -> str | None:
        if not category:
            return None
        return self.waykite_category.get(category.strip().lower())

    def map_type_string(self, text: str | None) -> str | None:
        if not text:
            return None
        low = text.lower()
        for rule in self.string_rules:
            for kw in rule.get("keywords", []):
                if kw.lower() in low:
                    return rule["key"]
        return None
