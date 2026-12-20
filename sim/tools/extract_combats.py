"""Extract entity-level combat records from archived games, for engine validation.

    .venv/bin/python sim/tools/extract_combats.py            # all games in data/games
    .venv/bin/python sim/tools/extract_combats.py <game_id>

Writes sim/data/combats/<game_id>.json: a list of stages (Duos: one per pairing of
fighting warbands; solo: one per combat):
  {game, round, stage, tiers: {a, b}, attacks: [{att, def, side, pre: {a: [...], b: [...]}}],
   end: {a: [...], b: [...]} | null}
Side "a" = minions controlled by the local player, "b" = the opponent ("Bob" entity).
Each minion: {id, card, atk, hp, max_hp, pos, kw: [...], ench: [card ids attached]}.
`pre` is the state right before that attack's block starts (Rally not yet triggered), so
the `pre` of attack k+1 is the state after attack k (including deaths and deathrattles).
"""
from __future__ import annotations

import gzip
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from hsbg.bg import BGExtractor, MINIONS  # noqa: E402
from hsbg.cards import CardDB  # noqa: E402

OUT = ROOT / "sim" / "data" / "combats"


def _soc_cards() -> set[str]:
    """Card ids whose text or tags say Start of Combat (plus the Deity helper)."""
    cards = json.loads((ROOT / "sim" / "data" / "cards_bg.json").read_text())["cards"]
    out = {k for k, c in cards.items()
           if "START_OF_COMBAT" in c["tags"] or "Start of Combat" in (c["text"] or "")}
    return out | {"BG_OldGod"}


SOC_CARDS = _soc_cards()
KW_TAGS = ["TAUNT", "DIVINE_SHIELD", "WINDFURY", "MEGA_WINDFURY", "REBORN", "POISONOUS",
           "VENOMOUS", "STEALTH", "KEYWORD_RESILIENT", "CLEAVE"]


class CombatRecorder(BGExtractor):
    def __init__(self, db):
        super().__init__(db)
        self.records: list[dict] = []
        self.cur: dict | None = None
        # Rapid Reanimation copies hidden in SETASIDE (no card id) until they enter play:
        # snapshot at reveal, keyed by entity id
        self.revealed: dict[int, dict] = {}

    # -- snapshots ------------------------------------------------------- #
    def ench_of(self) -> dict[int, list[str]]:
        out: dict[int, list[str]] = {}
        for e in self.p.entities.values():
            if e.get("CARDTYPE") == "ENCHANTMENT" and e.get("ZONE") == "PLAY" and e.get("ATTACHED"):
                out.setdefault(e.get("ATTACHED"), []).append(e.card_id)
        return out

    def board(self, pid, zone="PLAY", creator_dbid=None) -> list[dict]:
        ench = self.ench_of()
        res = []
        for e in self.zone(pid, zone, MINIONS):
            if creator_dbid is not None and e.get("CREATOR_DBID") != creator_dbid:
                continue
            hp = e.get("HEALTH") - e.get("DAMAGE")
            res.append({
                "id": e.id, "card": e.card_id, "atk": e.get("ATK"), "hp": hp,
                "max_hp": e.get("HEALTH"), "pos": e.get("ZONE_POSITION"),
                "kw": [t for t in KW_TAGS if e.get(t)],
                "ench": ench.get(e.id, []),
                "sd": [e.get(f"TAG_SCRIPT_DATA_NUM_{i}") or 0 for i in (1, 2, 3, 4)],
                "av": [e.get("SCORE_VALUE_1") or 0, e.get("SCORE_VALUE_2") or 0],
            })
        return sorted(res, key=lambda m: m["pos"])

    def boards(self) -> dict:
        bob = self.bob
        return {"a": self.board(self.lpid()), "b": self.board(bob.player_id) if bob else []}

    def waiting(self, who) -> list:
        """Copies waiting to be resummoned (Teron's Rapid Reanimation, dbf 98728)."""
        return self.board(who.player_id, "SETASIDE", 98728) if who else []

    def player_ench(self, who) -> list:
        """Enchantments on a side's player or hero entity: [card, NUM_1, NUM_2] (the
        "this game" tribe bonuses such as BG25_011pe live here)."""
        if who is None:
            return []
        hero = self.hero_of(who)
        targets = {who.id, hero.id if hero else None}
        return [[e.card_id, e.get("TAG_SCRIPT_DATA_NUM_1") or 0, e.get("TAG_SCRIPT_DATA_NUM_2") or 0]
                for e in self.p.entities.values()
                if e.get("CARDTYPE") == "ENCHANTMENT" and e.get("ZONE") == "PLAY"
                and e.get("ATTACHED") in targets]

    def hero_power(self, who) -> dict | None:
        """The side's hero power in play: card, counters and Avenge progress."""
        if who is None:
            return None
        # the combat copy is in PLAY, or (e.g. Teron) waiting in SETASIDE: newest wins
        cands = [e for e in self.p.entities.values()
                 if e.get("CARDTYPE") == "HERO_POWER" and e.get("ZONE") in ("PLAY", "SETASIDE")
                 and e.get("CONTROLLER") == who.player_id and e.card_id]
        if not cands:
            return None
        e = max(cands, key=lambda x: (x.get("ZONE") == "PLAY", x.id))
        return self.hp_info(e)

    @staticmethod
    def hp_info(e) -> dict:
        return {"card": e.card_id,
                "sd": [e.get("TAG_SCRIPT_DATA_NUM_1") or 0, e.get("TAG_SCRIPT_DATA_NUM_2") or 0],
                "av": [e.get("SCORE_VALUE_1") or 0, e.get("SCORE_VALUE_2") or 0]}

    def hand(self, who) -> list:
        """A side's minions in hand (known card ids only), in hand order."""
        if who is None:
            return []
        hs = [e for e in self.p.entities.values()
              if e.get("ZONE") == "HAND" and e.get("CONTROLLER") == who.player_id
              and e.get("CARDTYPE") == "MINION" and e.card_id]
        return [self.snap_minion(e) for e in sorted(hs, key=lambda x: (x.get("ZONE_POSITION") or 0, x.id))]

    def secrets(self, who) -> list:
        """Akazamzarak Secrets and the Deity (C'Thun objective) of a side's warband, as
        they stand now: card, counters, Deity progress / threshold / C'Thun stats / done."""
        if who is None:
            return []
        out = []
        for e in self.p.entities.values():
            cid = e.card_id or ""
            if (e.get("ZONE") == "SECRET" and e.get("CONTROLLER") == who.player_id
                    and (not cid or cid.startswith("TB_Bacon_Secrets_") or cid == "BG_OldGod")):
                out.append({"id": e.id, "card": cid,
                            "sd": [e.get(f"TAG_SCRIPT_DATA_NUM_{i}") or 0 for i in (1, 2, 3, 4)],
                            "qp": e.get("QUEST_PROGRESS") or 0,
                            "qt": e.get("QUEST_PROGRESS_TOTAL") or 0,
                            "ov": [e.get("BACON_EVOLUTION_CARD_OVERWRITE_ATK") or 0,
                                   e.get("BACON_EVOLUTION_CARD_OVERWRITE_HEALTH") or 0],
                            "done": e.get("SCORE_VALUE_1") or 0,
                            # the Deity's god (C'Thun / N'Zoth / Y'Shaarj), as a card id
                            "god": self.db.by_dbf.get(e.get("BACON_EVOLUTION_CARD_ID")
                                                      or e.get("TAG_SCRIPT_DATA_NUM_6") or 0, "")})
        return sorted(out, key=lambda x: x["id"])

    def stage_key(self):
        mine, theirs = self.hero_of(self.local), self.hero_of(self.bob)
        return (mine.id if mine else None, theirs.id if theirs else None)

    # -- hooks ----------------------------------------------------------- #
    def start_combat(self, r):
        super().start_combat(r)
        self.cur = None
        self.soc = {"pre": None, "triggers": [], "penc": None, "hp": None}
        self.soc_open = True  # until the first attack

    def snap_minion(self, e) -> dict:
        ench = self.ench_of()
        return {"id": e.id, "card": e.card_id, "atk": e.get("ATK"),
                "hp": e.get("HEALTH") - e.get("DAMAGE"), "max_hp": e.get("HEALTH"),
                "pos": e.get("ZONE_POSITION"), "kw": [t for t in KW_TAGS if e.get(t)],
                "ench": ench.get(e.id, []),
                "sd": [e.get(f"TAG_SCRIPT_DATA_NUM_{i}") or 0 for i in (1, 2, 3, 4)],
                "av": [e.get("SCORE_VALUE_1") or 0, e.get("SCORE_VALUE_2") or 0]}

    def on_tag(self, e, tag, old, new, created):
        """Damage to our hero at the end of a lost combat. The tag sits on the player who
        was hit; in Duos it updates once per team hero copy (X, then 2X), so keep the first."""
        if (tag == "DAMAGE_DEALT_TO_HERO_LAST_TURN" and self.phase == "combat"
                and self.cur is not None and new and e is self.local
                and "hero_hit" not in self.cur):
            self.cur["hero_hit"] = {"side": "a", "damage": new}
        super().on_tag(e, tag, old, new, created)

    def on_block_start(self, b):
        """Start of Combat: top-level TRIGGER blocks by combat minions / hero powers /
        secrets before the first attack. Snapshot the boards at the first one."""
        if (self.phase == "combat" and getattr(self, "soc_open", False) and b.type == "TRIGGER"
                and b.depth == 0 and b.entity is not None
                and b.entity.get("CARDTYPE") in ("MINION", "HERO_POWER", "SPELL")
                and b.entity.get("ZONE") in ("PLAY", "SECRET", "SETASIDE")):
            pids = {self.lpid(): "a", self.bob.player_id if self.bob else None: "b"}
            side = pids.get(b.entity.get("CONTROLLER"))
            both = self.board(self.lpid()) and self.bob and self.board(self.bob.player_id)
            if side is not None and b.entity.card_id in SOC_CARDS and both:
                if self.soc["pre"] is None:
                    self.soc["pre"] = self.boards()
                    self.soc["penc"] = {"a": self.player_ench(self.local), "b": self.player_ench(self.bob)}
                    self.soc["hp"] = {"a": self.hero_power(self.local), "b": self.hero_power(self.bob)}
                    self.soc["sec"] = {"a": self.secrets(self.local), "b": self.secrets(self.bob)}
                    # minions in hand (Flighty Scout, Choral Mrrrglr, Costume Enthusiast);
                    # only cards the log names (an opponent's hand is usually hidden)
                    self.soc["hand"] = {k: self.hand(w) for k, w in (("a", self.local), ("b", self.bob))}
                    # "your Tavern spells give an extra +A/+H" (player tags)
                    self.soc["spell"] = {k: [w.get("TAVERN_SPELL_ATTACK_INCREASE") or 0,
                                             w.get("TAVERN_SPELL_HEALTH_INCREASE") or 0] if w else [0, 0]
                                         for k, w in (("a", self.local), ("b", self.bob))}
                # Duos: both opponents' (or both teammates') hero powers sit with one
                # player, so `hero_power` may pick the one not fighting; a hero power that
                # fires at Start of Combat is the fighting hero's
                if b.entity.get("CARDTYPE") == "HERO_POWER" and self.soc["hp"] is not None:
                    self.soc["hp"][side] = self.hp_info(b.entity)
                self.soc["triggers"].append({"id": b.entity.id, "card": b.entity.card_id,
                                             "side": side, "type": b.entity.get("CARDTYPE")})
        super().on_block_start(b)

    def on_attack(self, b):
        if self.phase == "combat" and b.entity is not None and b.target is not None:
            key = self.stage_key()
            if self.cur is None or self.cur["_key"] != key:
                mine, theirs = self.hero_of(self.local), self.hero_of(self.bob)
                self.cur = {
                    "_key": key, "game": self.game_id, "round": self.round,
                    "stage": sum(1 for r in self.records if r["round"] == self.round) + 1,
                    "heroes": {"a": mine.card_id if mine else None, "b": theirs.card_id if theirs else None},
                    "tiers": {"a": self.tier_of(mine), "b": self.tier_of(theirs)},
                    "attacks": [], "end": None,
                    # Duos: 15 until two teams remain (CAP_ENABLED goes to 0)
                    "cap": {"value": self.p.game_entity.get("BACON_COMBAT_DAMAGE_CAP") or 0,
                            "enabled": self.p.game_entity.get("BACON_COMBAT_DAMAGE_CAP_ENABLED") or 0},
                    "soc": self.soc if not any(r["round"] == self.round for r in self.records) else None,
                }
                self.records.append(self.cur)
            self.soc_open = False
            side = "a" if b.entity.get("CONTROLLER") == self.lpid() else "b"
            self.cur["attacks"].append({"att": b.entity.id, "def": b.target.id, "side": side,
                                        "pre": self.boards(),
                                        "penc": {"a": self.player_ench(self.local),
                                                 "b": self.player_ench(self.bob)},
                                        "wait": {"a": self.waiting(self.local),
                                                 "b": self.waiting(self.bob)},
                                        "hp": {"a": self.hero_power(self.local),
                                               "b": self.hero_power(self.bob)},
                                        "sec": {"a": self.secrets(self.local),
                                                "b": self.secrets(self.bob)}})
        super().on_attack(b)

    def tier_of(self, hero):
        if hero is None:
            return None
        pl = next((p for p in self.p.players.values() if p.get("HERO_ENTITY") == hero.id), None)
        for src in (hero, pl):
            if src is not None and src.get("PLAYER_TECH_LEVEL"):
                return src.get("PLAYER_TECH_LEVEL")
        return None

    def end_combat(self):
        if self.phase == "combat" and self.cur is not None and self.cur["end"] is None:
            self.cur["end"] = self.boards()
        super().end_combat()


def add_hidden_waiting(records: list[dict], copies: set[int]):
    """A Rapid Reanimation copy (hidden while it waits) was waiting during the attacks of
    its stage before it first shows up on the board; use that first appearance."""
    for st in records:
        atts = st["attacks"]
        for side in ("a", "b"):
            for cid in copies:
                first = next((k for k, a in enumerate(atts)
                              if any(m["id"] == cid for m in a["pre"][side])), None)
                if not first:  # absent, or already on the board at the stage start
                    continue
                snap = next(m for m in atts[first]["pre"][side] if m["id"] == cid)
                for a in atts[:first]:
                    w = a.setdefault("wait", {"a": [], "b": []})
                    if not any(m["id"] == cid for m in w[side]):
                        w[side].append(snap)


def extract(game_dir: Path, db: CardDB) -> list[dict]:
    meta = json.loads((game_dir / "game.json").read_text())
    with gzip.open(game_dir / "power.log.gz", "rt", encoding="utf-8", errors="replace") as fh:
        lines = fh.readlines()
    segs = meta.get("segments") or [{"lines": len(lines)}]
    out, pos = [], 0
    for seg in segs:
        part = lines[pos:pos + seg["lines"]]
        pos += seg["lines"]
        rec = CombatRecorder(db)
        rec.game_id = game_dir.name
        rec.run(part)
        if rec.phase == "combat" and rec.cur is not None and rec.cur["end"] is None:
            rec.cur["incomplete"] = True  # log ended mid-combat
        copies = {e.id for e in rec.p.entities.values()
                  if e.get("CREATOR_DBID") == 98728 and e.get("CARDTYPE") == "MINION"}
        add_hidden_waiting(rec.records, copies)
        # opponent Secrets are often hidden (no card id) until they trigger: fill in later ids
        for st in rec.records:
            for a in st["attacks"] + ([st["soc"]] if st.get("soc") else []):
                for side in (a.get("sec") or {}).values():
                    for x in side:
                        if not x["card"]:
                            x["card"] = rec.p.entities[x["id"]].card_id or ""
        out += rec.records
    for r in out:
        r.pop("_key", None)
    # outcome per round from game.json (damage taken by the local team is reliable;
    # damage dealt isn't in Duos)
    rounds = {r.get("round"): r for r in meta.get("rounds", [])}
    for r in out:
        cb = (rounds.get(r["round"]) or {}).get("combat") or {}
        r["result"] = cb.get("result")
        r["damage_taken"] = cb.get("damage_taken")
    return out


def main():
    db = CardDB(ROOT / "data" / "cards")
    games = sorted((ROOT / "data" / "games").glob("*/game.json"))
    if len(sys.argv) > 1:
        games = [g for g in games if g.parent.name in sys.argv[1:]]
    OUT.mkdir(parents=True, exist_ok=True)
    for g in games:
        recs = extract(g.parent, db)
        (OUT / f"{g.parent.name}.json").write_text(json.dumps(recs, separators=(",", ":")))
        n_att = sum(len(r["attacks"]) for r in recs)
        print(f"{g.parent.name}: {len(recs)} stages, {n_att} attacks")


if __name__ == "__main__":
    main()
