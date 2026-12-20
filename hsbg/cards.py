"""Card database for Battlegrounds.

Primary source: data/client/cards.json, extracted from the installed game client
(`.venv/bin/python -m hsbg extract`) — exactly the card data of the build you play,
with text templates whose numbers are filled from in-game values (see fill_text).

Fallback sources, merged by dbfId:
  * Blizzard's official card library (hearthstone.blizzard.com) — current BG
    balance (stats, text, tier) and official BG renders. Preferred.
  * HearthstoneJSON — maps the log's string card ids (e.g. BGS_004) to dbfIds,
    covers non-pool cards (buttons, tokens, hero powers) and provides art crops.
    Its BG stats/text can lag behind balance patches, so it is only a fallback.

Neither source is trusted for in-game stats: the replay always uses the values
from the log. Mismatches between the log and the library are reported per game.
"""
from __future__ import annotations

import json
import re
import time
import urllib.parse
import urllib.request
from pathlib import Path

HSJSON_URL = "https://api.hearthstonejson.com/v1/latest/enUS/cards.json"
BLIZZARD_URL = "https://hearthstone.blizzard.com/en-us/api/cards"
BLIZZARD_TYPES = ["", "hero", "minion", "quest", "reward", "anomaly", "spell", "trinket", "timewarp", "buddy"]
MAX_AGE = 24 * 3600
UA = {"User-Agent": "Mozilla/5.0 (hsbg-log-archiver)"}


def _get_json(url: str):
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)


class CardDB:
    def __init__(self, cache_dir: Path, refresh: bool = False, offline: bool = False):
        cache_dir.mkdir(parents=True, exist_ok=True)
        self.path = cache_dir / "cards.compact.json"  # HearthstoneJSON, compacted
        self.bliz_path = cache_dir / "cards.blizzard.json"  # Blizzard library, by dbfId
        for path, fn, label in ((self.path, self._download_hsjson, "HearthstoneJSON"),
                                (self.bliz_path, self._download_blizzard, "Blizzard card library")):
            stale = not path.exists() or time.time() - path.stat().st_mtime > MAX_AGE
            if (refresh or stale) and not offline:
                try:
                    fn()
                except Exception as exc:  # network trouble: keep using the old cache
                    print(f"warning: could not download {label} ({exc})"
                          + ("" if path.exists() else "; continuing without it"))
        self.hsj: dict[str, dict] = json.loads(self.path.read_text()) if self.path.exists() else {}
        bliz = json.loads(self.bliz_path.read_text()) if self.bliz_path.exists() else {}
        self.bliz: dict[int, dict] = {int(k): v for k, v in bliz.items()}
        self.golden_of: dict[int, int] = {}  # golden dbf -> base dbf
        for dbf, c in self.bliz.items():
            if c.get("golden_dbf"):
                self.golden_of[c["golden_dbf"]] = dbf
        self.by_dbf = {c["dbf"]: cid for cid, c in self.hsj.items() if "dbf" in c}
        client_dir = cache_dir.parent / "client"
        cpath = client_dir / "cards.json"
        self.client: dict[str, dict] = json.loads(cpath.read_text()) if cpath.exists() else {}
        self.art_dir = client_dir / "art"
        for cid, c in self.client.items():
            self.by_dbf.setdefault(c["dbf"], cid)
        self._cache: dict[str, dict] = {}

    # ------------------------------------------------------------------ #
    # downloads
    # ------------------------------------------------------------------ #
    def _download_hsjson(self):
        raw = _get_json(HSJSON_URL)
        compact = {}
        for c in raw:
            d = {"name": c.get("name", ""), "type": c.get("type", "")}
            if "dbfId" in c:
                d["dbf"] = c["dbfId"]
            if c.get("techLevel"):
                d["tier"] = c["techLevel"]
            races = c.get("races") or ([c["race"]] if c.get("race") else [])
            if races:
                d["races"] = [r.title() for r in races]
            if c.get("text"):
                d["text"] = clean_text(c["text"])
            if c.get("attack") is not None and c.get("health") is not None:
                d["stats"] = f'{c["attack"]}/{c["health"]}'
            if c.get("battlegroundsPremiumDbfId"):
                d["golden_dbf"] = c["battlegroundsPremiumDbfId"]
            compact[c["id"]] = d
        _write_json(self.path, compact)

    def _download_blizzard(self):
        out: dict[int, dict] = {}
        for bg_type in BLIZZARD_TYPES:
            page = 1
            while True:
                q = {"gameMode": "battlegrounds", "locale": "en_US", "pageSize": 500, "page": page}
                if bg_type:
                    q["bgCardType"] = bg_type
                data = _get_json(BLIZZARD_URL + "?" + urllib.parse.urlencode(q))
                for c in data.get("cards", []):
                    out[c["id"]] = _compact_blizzard(c)
                if page >= data.get("pageCount", 1):
                    break
                page += 1
        if len(out) < 500:
            raise RuntimeError(f"only {len(out)} cards returned")
        _write_json(self.bliz_path, out)

    # ------------------------------------------------------------------ #
    # lookups
    # ------------------------------------------------------------------ #
    def get(self, card_id: str) -> dict:
        """Merged info for a log card id. Keys: name, type, tier, races, text,
        stats, dbf, img (BG render), golden (bool), src ('blizzard'|'hsjson')."""
        if card_id in self._cache:
            return self._cache[card_id]
        if card_id in self.client:
            d = self._from_client(card_id)
            self._cache[card_id] = d
            return d
        h = self.hsj.get(card_id, {})
        d = dict(h)
        d.pop("golden_dbf", None)
        dbf = h.get("dbf")
        b = self.bliz.get(dbf) if dbf else None
        golden_base = self.bliz.get(self.golden_of.get(dbf)) if dbf else None
        if b:
            d.update({k: v for k, v in b.items() if k in ("name", "text", "stats", "tier") and v})
            if b.get("img"):
                d["img"] = b["img"]
            d["src"] = "blizzard"
        elif golden_base:
            # Golden minion: Blizzard only publishes the base card + its golden render.
            d["name"] = golden_base.get("name") or d.get("name", "")
            if golden_base.get("img_gold"):
                d["img"] = golden_base["img_gold"]
            if golden_base.get("tier"):
                d["tier"] = golden_base["tier"]
            d["golden"] = True
            d["src"] = "hsjson"
        elif h:
            d["src"] = "hsjson"
        if card_id.endswith("_G") or card_id.startswith("TB_BaconUps"):
            d["golden"] = True
        self._cache[card_id] = d
        return d

    def _from_client(self, card_id: str) -> dict:
        c = self.client[card_id]
        d = {"name": c.get("name", ""), "type": c.get("type", ""), "dbf": c["dbf"], "src": "client"}
        for k in ("tier", "races", "cls", "tpl", "nums", "builder", "golden"):
            if c.get(k):
                d[k] = c[k]
        if c.get("type") == "MINION":
            d["stats"] = f'{c.get("atk", 0)}/{c.get("hp", 0)}'
        if c.get("tpl"):
            d["text"] = clean_text(fill_text(c["tpl"], c.get("nums", []), c.get("builder", 0)))
        art = c.get("art") or self.client.get(c.get("base_id", ""), {}).get("art")
        if art:
            d["art"] = art  # exported to data/client/art/<art>.webp by `hsbg extract`
        b = self.bliz.get(c["dbf"])  # official render, only as an optional fallback image
        if b and b.get("img"):
            d["img"] = b["img"]
        return d

    def name(self, card_id: str, fallback: str = "") -> str:
        return self.get(card_id).get("name") or fallback or card_id or "?"

    def base_of(self, card_id: str) -> str:
        """Non-golden card id for a golden Battlegrounds minion (for art fallbacks)."""
        if self.client.get(card_id, {}).get("base_id"):
            return self.client[card_id]["base_id"]
        if not (card_id.endswith("_G") or card_id.startswith("TB_BaconUps")):
            return ""
        dbf = self.hsj.get(card_id, {}).get("dbf")
        base_dbf = self.golden_of.get(dbf)
        if base_dbf and base_dbf in self.by_dbf:
            return self.by_dbf[base_dbf]
        if card_id.endswith("_G") and card_id[:-2] in self.hsj:
            return card_id[:-2]
        if not hasattr(self, "_by_name"):
            self._by_name = {}
            for cid, c in self.hsj.items():
                if c.get("type") == "MINION" and c.get("tier") and not cid.endswith("_G") \
                        and not cid.startswith("TB_BaconUps"):
                    self._by_name.setdefault(c["name"], cid)
        return self._by_name.get(self.hsj.get(card_id, {}).get("name", ""), "")

    def by_dbf_id(self, dbf: int) -> str:
        return self.by_dbf.get(dbf, "")

    @property
    def by_id(self):  # backwards compatibility
        return self.hsj


def _compact_blizzard(c: dict) -> dict:
    bg = c.get("battlegrounds") or {}
    d = {"name": c.get("name", "")}
    if c.get("text"):
        d["text"] = clean_text(c["text"])
    if c.get("attack") is not None and c.get("health") is not None and c.get("cardTypeId") == 4:
        d["stats"] = f'{c["attack"]}/{c["health"]}'
    if bg.get("tier"):
        d["tier"] = bg["tier"]
    if bg.get("image") or c.get("image"):
        d["img"] = bg.get("image") or c.get("image")
    if bg.get("imageGold"):
        d["img_gold"] = bg["imageGold"]
    if bg.get("upgradeId"):
        d["golden_dbf"] = bg["upgradeId"]
    return d


def _write_json(path: Path, obj):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(obj, ensure_ascii=False))
    tmp.replace(path)


def fill_text(tpl: str, nums: list, builder: int = 0, defaults: list | None = None) -> str:
    """Fill a client text template with script-data values (TAG_SCRIPT_DATA_NUM_1..6).

    Template syntax (from the client's CARD table):
      {N}          value of TAG_SCRIPT_DATA_NUM_(N+1); for N>=2 without such a value,
                   the card's default of {N-2} (e.g. "spend {2} Gold ({0} left!)")
      @            builder 7: the NUM_1 counter itself; otherwise separates the normal
                   text from an alternate text, used when a value only the alternate text
                   shows differs from the card's default, or a "{0} left" counter hit 0
      |4(a, b)     singular/plural chosen by the preceding number
      [x]          manual line breaks (keep \n)
    Kept in sync with fillText() in web/cards.js.
    """
    nums = list(nums or [])
    defaults = list(nums if defaults is None else defaults)

    def dval(i):
        return defaults[i] if i < len(defaults) and defaults[i] is not None else 0

    def val(i):
        if i < len(nums) and nums[i] is not None:
            return nums[i]
        if i >= 2 and i - 2 < len(defaults) and defaults[i - 2] is not None:
            return defaults[i - 2]  # {2}/{3} usually show the starting value of counter {0}/{1}
        return 0
    t = tpl
    if "@" in t and builder == 7:
        t = t.replace("@", str(val(0)))
    elif "@" in t:
        parts = t.split("@")
        base, alt = parts[0], parts[-1]
        idx_base = {int(i) for i in re.findall(r"\{(\d)\}", base)}
        idx_alt = {int(i) for i in re.findall(r"\{(\d)\}", alt)}
        use_alt = any(val(i) != dval(i) for i in idx_alt - idx_base) or (
            0 in idx_base and 0 not in idx_alt and val(0) == 0)
        t = alt if use_alt else base
    t = re.sub(r"\{(\d)\}", lambda m: str(val(int(m[1]))), t)
    t = re.sub(r"(\d+)([^\d|]*?)\|4\(([^,)]*),\s*([^)]*)\)",
               lambda m: m[1] + m[2] + (m[3] if m[1] == "1" else m[4]), t)
    return t


def clean_text(t: str) -> str:
    t = t.replace("[x]", "").replace("\n", " ").replace("_", " ")
    t = re.sub(r"<[^>]+>", "", t)
    t = re.sub(r"[$#](\d+)", r"\1", t)
    t = re.sub(r"\{\d\}", "X", t)
    return re.sub(r"\s+", " ", t).strip()
