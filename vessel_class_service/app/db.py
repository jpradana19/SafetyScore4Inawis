from __future__ import annotations

import sqlite3
from pathlib import Path
from typing import Any


SCHEMA = """
CREATE TABLE IF NOT EXISTS ais_latest (
  mmsi TEXT PRIMARY KEY,
  imo TEXT,
  name TEXT,
  callsign TEXT,
  lon REAL,
  lat REAL,
  utc_time TEXT,
  ship_type INTEGER,
  shipTypeRegistered TEXT,
  ais_stamp TEXT,
  source TEXT,
  updated_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_ais_imo ON ais_latest(imo);
CREATE INDEX IF NOT EXISTS idx_ais_callsign ON ais_latest(callsign);
CREATE INDEX IF NOT EXISTS idx_ais_name ON ais_latest(name);

CREATE TABLE IF NOT EXISTS type_last_known (
  mmsi TEXT PRIMARY KEY,
  ship_type INTEGER,
  source TEXT,
  updated_at TEXT
);

CREATE TABLE IF NOT EXISTS resolved_type (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  imo TEXT,
  mmsi TEXT,
  vessel_class_key TEXT,
  type_source TEXT,
  raw_type TEXT,
  updated_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_resolved_imo ON resolved_type(imo);
CREATE INDEX IF NOT EXISTS idx_resolved_mmsi ON resolved_type(mmsi);

CREATE TABLE IF NOT EXISTS watcher_state (
  key TEXT PRIMARY KEY,
  value TEXT
);
"""


class ResolveDb:
    def __init__(self, path: Path) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        self.path = path
        self.conn = sqlite3.connect(str(path), check_same_thread=False)
        self.conn.row_factory = sqlite3.Row
        self.conn.executescript(SCHEMA)
        self.conn.commit()

    def close(self) -> None:
        self.conn.close()

    def upsert_ais(self, row: dict[str, Any]) -> None:
        self.conn.execute(
            """
            INSERT INTO ais_latest(
              mmsi, imo, name, callsign, lon, lat, utc_time, ship_type,
              shipTypeRegistered, ais_stamp, source, updated_at
            ) VALUES (
              :mmsi, :imo, :name, :callsign, :lon, :lat, :utc_time, :ship_type,
              :shipTypeRegistered, :ais_stamp, :source, :updated_at
            )
            ON CONFLICT(mmsi) DO UPDATE SET
              imo=excluded.imo,
              name=excluded.name,
              callsign=excluded.callsign,
              lon=excluded.lon,
              lat=excluded.lat,
              utc_time=excluded.utc_time,
              ship_type=excluded.ship_type,
              shipTypeRegistered=excluded.shipTypeRegistered,
              ais_stamp=excluded.ais_stamp,
              source=excluded.source,
              updated_at=excluded.updated_at
            """,
            row,
        )

    def set_type_last_known(self, mmsi: str, ship_type: int, source: str, updated_at: str) -> None:
        self.conn.execute(
            """
            INSERT INTO type_last_known(mmsi, ship_type, source, updated_at)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(mmsi) DO UPDATE SET
              ship_type=excluded.ship_type,
              source=excluded.source,
              updated_at=excluded.updated_at
            """,
            (mmsi, ship_type, source, updated_at),
        )

    def commit(self) -> None:
        self.conn.commit()

    def get_watcher_value(self, key: str) -> str | None:
        cur = self.conn.execute("SELECT value FROM watcher_state WHERE key=?", (key,))
        row = cur.fetchone()
        return None if row is None else row["value"]

    def set_watcher_value(self, key: str, value: str) -> None:
        self.conn.execute(
            """
            INSERT INTO watcher_state(key, value) VALUES (?, ?)
            ON CONFLICT(key) DO UPDATE SET value=excluded.value
            """,
            (key, value),
        )
        self.conn.commit()

    def find_ais(
        self,
        *,
        imo: str | None = None,
        mmsi: str | None = None,
        callsign: str | None = None,
        name: str | None = None,
    ) -> dict[str, Any] | None:
        clauses = []
        params: list[Any] = []
        if imo:
            clauses.append("imo = ?")
            params.append(imo)
        if mmsi:
            clauses.append("mmsi = ?")
            params.append(mmsi)
        if callsign:
            clauses.append("callsign = ?")
            params.append(callsign)
        if name:
            clauses.append("name = ?")
            params.append(name)
        if not clauses:
            return None
        # Priority: prefer exact match order by trying imo/mmsi first via OR with ORDER
        sql = f"SELECT * FROM ais_latest WHERE {' OR '.join(clauses)} LIMIT 5"
        rows = [dict(r) for r in self.conn.execute(sql, params).fetchall()]
        if not rows:
            return None
        # Prefer IMO match, then MMSI
        if imo:
            for r in rows:
                if r.get("imo") == imo:
                    return r
        if mmsi:
            for r in rows:
                if r.get("mmsi") == mmsi:
                    return r
        return rows[0]

    def get_type_history(self, mmsi: str) -> int | None:
        cur = self.conn.execute(
            "SELECT ship_type FROM type_last_known WHERE mmsi=?", (mmsi,)
        )
        row = cur.fetchone()
        return None if row is None else int(row["ship_type"])

    def save_resolved(
        self,
        *,
        imo: str | None,
        mmsi: str | None,
        vessel_class_key: str,
        type_source: str,
        raw_type: str | None,
        updated_at: str,
    ) -> None:
        self.conn.execute(
            """
            INSERT INTO resolved_type(imo, mmsi, vessel_class_key, type_source, raw_type, updated_at)
            VALUES (?, ?, ?, ?, ?, ?)
            """,
            (imo, mmsi, vessel_class_key, type_source, raw_type, updated_at),
        )
        self.conn.commit()
