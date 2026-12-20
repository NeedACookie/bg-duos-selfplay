"""Low-level Power.log reader: splits a log into games and replays one game's
GameState lines into an entity/tag model, notifying a listener of changes.

Only `GameState.*` lines are interpreted (they carry the full, server-ordered
state). `PowerTaskList` lines duplicate the same information and are kept only
in the raw archive.
"""
from __future__ import annotations

import json
import re
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path

LINE_RE = re.compile(r"^[DIWE] (\d{2}):(\d{2}):(\d{2})(?:\.(\d+))? (\w+)\.(\w+)\(\) - (.*)$")
REF_RE = re.compile(
    r"\[entityName=(?P<name>.*?) id=(?P<id>\d+) zone=\w+ zonePos=-?\d+ cardId=(?P<card>\S*) player=\d+\]"
)
ANY_ID_RE = re.compile(r"\bid=(\d+)")


# --------------------------------------------------------------------------- #
# Splitting raw files into games
# --------------------------------------------------------------------------- #
@dataclass
class RawGame:
    lines: list[str]
    start: datetime | None
    end: datetime | None
    source: Path


def _session_start(path: Path) -> datetime | None:
    """Session folders look like Hearthstone_2026_12_16_20_13_04."""
    m = re.search(r"(\d{4})_(\d{2})_(\d{2})_(\d{2})_(\d{2})_(\d{2})", path.parent.name)
    if not m:
        return None
    return datetime(*map(int, m.groups()))


def split_games(path: Path) -> list[RawGame]:
    """Split a Power.log into per-game chunks (each starting at CREATE_GAME)."""
    base = _session_start(path)
    if base is None:  # legacy single-file location: fall back to file mtime date
        base = datetime.fromtimestamp(path.stat().st_mtime).replace(hour=0, minute=0, second=0)
    day = base.replace(hour=0, minute=0, second=0, microsecond=0)
    prev_t: timedelta | None = None

    games: list[RawGame] = []
    cur: RawGame | None = None
    with path.open("r", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            m = LINE_RE.match(line)
            dt = None
            if m:
                t = timedelta(hours=int(m[1]), minutes=int(m[2]), seconds=int(m[3]))
                if prev_t is not None and t < prev_t - timedelta(hours=1):
                    day += timedelta(days=1)  # crossed midnight
                prev_t = t
                dt = day + t
                if m[5] == "GameState" and m[7].strip() == "CREATE_GAME":
                    cur = RawGame([], dt, dt, path)
                    games.append(cur)
            if cur is not None:
                cur.lines.append(line)
                if dt:
                    cur.end = dt
    return games


# Tags the client logs by number only: HearthSim's names where known
# (hsbg/tag_names.json, from sim/tools/export_tag_names.py); others stay numeric.
try:
    _TAG_NAMES: dict[str, str] = json.loads(
        (Path(__file__).with_name("tag_names.json")).read_text())["names"]
except (OSError, ValueError, KeyError):
    _TAG_NAMES = {}


def tag_name(tag: str) -> str:
    return _TAG_NAMES.get(tag, tag) if tag.isdigit() else tag


# --------------------------------------------------------------------------- #
# Entity model
# --------------------------------------------------------------------------- #
def _val(v: str):
    v = v.strip()
    if v.lstrip("-").isdigit():
        return int(v)
    return v


@dataclass
class Entity:
    id: int
    card_id: str = ""
    name: str = ""  # name as printed in the log (localized), if seen
    tags: dict = field(default_factory=dict)
    # player entities only
    player_id: int | None = None
    account_hi: int | None = None

    def get(self, tag, default=0):
        return self.tags.get(tag, default)


@dataclass
class Block:
    type: str
    entity: Entity | None
    target: Entity | None
    depth: int
    seq: int
    data: dict = field(default_factory=dict)  # scratch space for listeners


@dataclass
class Choice:
    id: int
    player: str
    type: str
    seq: int
    source: str = ""
    options: list = field(default_factory=list)  # Entity
    chosen: list = field(default_factory=list)  # Entity
    data: dict = field(default_factory=dict)


class Listener:
    def on_tag(self, e: Entity, tag: str, old, new, created: bool): ...
    def on_block_start(self, b: Block): ...
    def on_block_end(self, b: Block): ...
    def on_choice(self, c: Choice): ...
    def on_chosen(self, c: Choice): ...


class GameParser:
    def __init__(self, listener: Listener | None = None):
        self.listener = listener or Listener()
        self.entities: dict[int, Entity] = {}
        self.game_entity: Entity | None = None
        self.players: dict[int, Entity] = {}  # PlayerID -> player entity
        self.names: dict[str, Entity] = {}  # player name -> player entity
        self.meta: dict = {}  # GameType, FormatType, ScenarioID, BuildNumber, ...
        self.player_names: dict[int, str] = {}
        self.blocks: list[Block] = []
        self.choices: dict[int, Choice] = {}
        self.seq = 0
        self.unresolved: set[str] = set()
        self._current: Entity | None = None
        self._choice: Choice | None = None
        self._chosen: Choice | None = None
        self._created_ctx = False

    # ---- feeding -------------------------------------------------------- #
    def feed_lines(self, lines):
        for line in lines:
            m = LINE_RE.match(line)
            if not m or m[5] != "GameState":
                continue
            self.feed(m[6], m[7])

    def feed(self, method: str, body: str):
        self.seq += 1
        if method == "DebugPrintPower":
            s = body.strip()
            if s.startswith("BLOCK_START"):
                # The client sometimes never logs a BLOCK_END (e.g. after
                # ARTIFICIAL_HISTORY_INTERRUPT); the indentation (4 spaces per
                # level) tells the true depth, so close any dangling blocks.
                depth = (len(body) - len(body.lstrip(" "))) // 4
                while len(self.blocks) > depth:
                    self.listener.on_block_end(self.blocks.pop())
            self._power(s)
        elif method == "DebugPrintGame":
            self._game_meta(body.strip())
        elif method == "DebugPrintEntityChoices":
            self._choices(body.strip())
        elif method == "DebugPrintEntitiesChosen":
            self._chosen_lines(body.strip())

    # ---- helpers -------------------------------------------------------- #
    def _entity(self, eid: int) -> Entity:
        e = self.entities.get(eid)
        if e is None:
            e = self.entities[eid] = Entity(eid)
        return e

    def resolve(self, ref: str) -> Entity | None:
        ref = ref.strip()
        if not ref or ref == "0":
            return None
        m = REF_RE.search(ref)
        if m:
            e = self._entity(int(m["id"]))
            name = m["name"]
            if name and not name.startswith("UNKNOWN ENTITY"):
                e.name = name
            if m["card"] and not e.card_id:
                e.card_id = m["card"]
            return e
        if ref.startswith("["):
            m2 = ANY_ID_RE.search(ref)
            return self._entity(int(m2[1])) if m2 else None
        if ref.isdigit():
            return self._entity(int(ref))
        if ref == "GameEntity":
            return self.game_entity
        if ref in self.names:
            return self.names[ref]
        # Unknown player name: bind to the only player without a real name.
        cands = [
            p for p in self.players.values()
            if not p.name or "UNKNOWN" in p.name.upper()
        ]
        if len(cands) == 1:
            cands[0].name = ref
            self.names[ref] = cands[0]
            return cands[0]
        # Battlegrounds renames the shared "tavern / opponent" player to the current
        # opponent's name each combat: bind to the only player with no account.
        cands = [p for p in self.players.values() if not p.account_hi]
        if len(cands) == 1 and len(self.players) == 2:
            self.names[ref] = cands[0]
            return cands[0]
        self.unresolved.add(ref)
        return None

    def set_tag(self, e: Entity, tag: str, value, created=False):
        tag = tag_name(tag)
        old = e.tags.get(tag)
        e.tags[tag] = value
        if old != value or created:
            self.listener.on_tag(e, tag, old, value, created)

    # ---- power lines ---------------------------------------------------- #
    def _power(self, s: str):
        if s.startswith("tag="):
            m = re.match(r"tag=(\S+) value=(.*)$", s)
            if m and self._current is not None:
                self.set_tag(self._current, m[1], _val(m[2]), created=self._created_ctx)
            return
        self._current = None
        self._created_ctx = False

        if s == "CREATE_GAME":
            return
        if s.startswith("GameEntity EntityID="):
            e = self._entity(int(s.split("=", 1)[1].split()[0]))
            e.name = "GameEntity"
            self.game_entity = self._current = e
            self._created_ctx = True
            return
        if s.startswith("Player EntityID="):
            m = re.match(r"Player EntityID=(\d+) PlayerID=(\d+)(?: GameAccountId=\[hi=(\d+) lo=(\d+)\])?", s)
            if m:
                e = self._entity(int(m[1]))
                e.player_id = int(m[2])
                e.account_hi = int(m[3]) if m[3] else None
                self.players[e.player_id] = e
                if e.player_id in self.player_names:
                    self._bind_name(e.player_id, self.player_names[e.player_id])
                self._current = e
                self._created_ctx = True
            return
        m = re.match(r"FULL_ENTITY - Creating ID=(\d+) CardID=(\S*)", s)
        if m:
            e = self._entity(int(m[1]))
            e.card_id = m[2] or e.card_id
            self._current, self._created_ctx = e, True
            return
        m = re.match(r"FULL_ENTITY - Updating (.+) CardID=(\S*)$", s)
        if m:
            e = self.resolve(m[1])
            if e:
                e.card_id = m[2] or e.card_id
                self._current, self._created_ctx = e, True
            return
        m = re.match(r"(SHOW_ENTITY|CHANGE_ENTITY) - Updating Entity=(.+) CardID=(\S*)$", s)
        if m:
            e = self.resolve(m[2])
            if e:
                if m[3]:
                    e.card_id = m[3]
                self._current = e
                self._created_ctx = m[1] == "SHOW_ENTITY"
            return
        m = re.match(r"HIDE_ENTITY - Entity=(.+) tag=(\S+) value=(\S+)", s)
        if m:
            e = self.resolve(m[1])
            if e:
                self.set_tag(e, m[2], _val(m[3]))
            return
        m = re.match(r"TAG_CHANGE Entity=(.+?) tag=(\S+) value=(\S+)", s)
        if m:
            e = self.resolve(m[1])
            if e:
                self.set_tag(e, m[2], _val(m[3]))
            return
        if s.startswith("BLOCK_START"):
            m = re.match(r"BLOCK_START BlockType=(\S+) Entity=(.+?) EffectCardId=(.*?) EffectIndex=\S* Target=(.+?) SubOption=", s)
            if not m:
                m = re.match(r"BLOCK_START BlockType=(\S+) Entity=(.+?) EffectCardId=(.*?) EffectIndex=\S* Target=(.+)$", s)
            if m:
                b = Block(m[1], self.resolve(m[2]), self.resolve(m[4]), len(self.blocks), self.seq)
                b.data["effect_card_id"] = m[3] if "System." not in m[3] else ""
            else:
                b = Block("UNKNOWN", None, None, len(self.blocks), self.seq)
            self.blocks.append(b)
            self.listener.on_block_start(b)
            return
        if s.startswith("BLOCK_END"):
            if self.blocks:
                self.listener.on_block_end(self.blocks.pop())
            return

    # ---- metadata / choices -------------------------------------------- #
    def _bind_name(self, pid: int, name: str):
        p = self.players.get(pid)
        if p is not None:
            p.name = name
            self.names[name] = p

    def _game_meta(self, s: str):
        m = re.match(r"PlayerID=(\d+), PlayerName=(.*)$", s)
        if m:
            self.player_names[int(m[1])] = m[2]
            self._bind_name(int(m[1]), m[2])
            return
        m = re.match(r"(\w+)=(.*)$", s)
        if m:
            self.meta[m[1]] = _val(m[2])

    def _choices(self, s: str):
        m = re.match(r"id=(\d+) Player=(.+?) TaskList=\S* ChoiceType=(\w+)", s)
        if m:
            self._choice = Choice(int(m[1]), m[2], m[3], self.seq)
            self.choices[self._choice.id] = self._choice
            self.listener.on_choice(self._choice)
            return
        if self._choice is None:
            return
        m = re.match(r"Source=(.*)$", s)
        if m:
            src = self.resolve(m[1])
            self._choice.source = src.card_id if src else m[1]
            return
        m = re.match(r"Entities\[\d+\]=(.+)$", s)
        if m:
            e = self.resolve(m[1])
            if e:
                self._choice.options.append(e)

    def _chosen_lines(self, s: str):
        m = re.match(r"id=(\d+) Player=(.+?) EntitiesCount=(\d+)", s)
        if m:
            self._chosen = self.choices.get(int(m[1]))
            if self._chosen is not None:
                self._chosen.chosen = []
                self.listener.on_chosen(self._chosen)
            return
        m = re.match(r"Entities\[\d+\]=(.+)$", s)
        if m and self._chosen is not None:
            e = self.resolve(m[1])
            if e:
                self._chosen.chosen.append(e)
