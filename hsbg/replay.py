"""Frame-by-frame replay timeline for the web replayer.

Each frame is the visible game state after one game action (a top-level block,
or a nested block during combat), stored as a delta against the previous frame:
    {"t": caption, "s": {changed state keys}, "hl": {...}?, "ch": {...}?}
The viewer forward-fills deltas into full states. All stats come from the log
(i.e. the actual values in this game), never from the card database.
"""
from __future__ import annotations

from .bg import CARD_TYPES, KEYWORDS, MINIONS, SHOP_TYPES, BGExtractor
from .powerlog import Block, Choice, Entity

EXTRAS = {"BATTLEGROUND_TRINKET", "BATTLEGROUND_QUEST_REWARD"}


class ReplayBuilder(BGExtractor):
    def __init__(self, db):
        super().__init__(db)
        self.frames: list[dict] = []
        self.prev: dict = {}
        self.live: set[int] = set()  # entities currently in PLAY or HAND
        self.card_ids: set[str] = set()
        self.pending_choice: Choice | None = None
        self.frame_rounds: list[int] = []
        self.setaside_new: list[int] = []   # entities created set-aside during this combat
        self.mate_boards: dict[int, dict] = {}

    # ------------------------------------------------------------------ #
    # state snapshot
    # ------------------------------------------------------------------ #
    def mini(self, e: Entity) -> dict:
        self.card_ids.add(e.card_id)
        d = {"id": e.id, "c": e.card_id}
        ct = e.get("CARDTYPE")
        if ct == "MINION":
            d["a"] = e.get("ATK")
            d["h"] = e.get("HEALTH") - e.get("DAMAGE")
            d["mh"] = e.get("HEALTH")
        else:
            d["t"] = ct
        if e.get("PREMIUM") == 1 or e.card_id.endswith("_G") or e.card_id.startswith("TB_BaconUps"):
            d["g"] = 1
        kw = [v for k, v in KEYWORDS.items() if e.get(k)]
        if kw:
            d["k"] = kw
        if e.get("FROZEN"):
            d["f"] = 1
        if e.get("UNPLAYABLE_VISUALS") or e.get("LITERALLY_UNPLAYABLE"):
            d["lk"] = 1  # locked in hand (drawn with chains in game)
        tier = e.get("TECH_LEVEL")
        if tier:
            d["tier"] = tier
        n = self.nums(e)
        if n:
            d["n"] = n
        return d

    def nums(self, e: Entity) -> list | None:
        """Live TAG_SCRIPT_DATA_NUM_1..6 of an entity whose text has placeholders."""
        if not self.db.get(e.card_id).get("tpl"):
            return None
        n = [e.tags.get(f"TAG_SCRIPT_DATA_NUM_{i}") for i in range(1, 7)]
        while n and n[-1] is None:
            n.pop()
        return n or None

    def hero_c(self, h: Entity | None) -> dict | None:
        if h is None:
            return None
        self.card_ids.add(h.card_id)
        return {
            "id": h.id, "c": h.card_id, "hp": h.get("HEALTH") - h.get("DAMAGE"),
            "mh": h.get("HEALTH"), "ar": h.get("ARMOR"), "tier": h.get("PLAYER_TECH_LEVEL") or None,
        }

    def state(self) -> dict:
        lp = self.lpid()
        bob = self.bob
        bp = bob.player_id if bob else None
        groups: dict = {}
        for eid in self.live:
            e = self.p.entities[eid]
            groups.setdefault((e.get("CONTROLLER"), e.get("ZONE")), []).append(e)

        def get(ctrl, zone, types):
            es = [e for e in groups.get((ctrl, zone), []) if e.get("CARDTYPE") in types]
            return [self.mini(e) for e in sorted(es, key=lambda e: (e.get("ZONE_POSITION"), e.id))]

        loc = self.local
        cur = self.hero_of(loc)
        me = self.hero_c(cur) or {}
        home = self.my_hero()
        if cur is not None and home is not None and cur.get("PLAYER_ID") != home.get("PLAYER_ID"):
            me["mate"] = 1  # Duos: your teammate's board is fighting
        me["gold"] = self.gold()
        me["gmax"] = loc.get("RESOURCES")
        hp = [e for e in groups.get((lp, "PLAY"), []) if e.get("CARDTYPE") == "HERO_POWER"]
        for e in hp:
            self.card_ids.add(e.card_id)
        me["powers"] = []
        for e in hp:
            p = {"c": e.card_id, "used": 1 if e.get("EXHAUSTED") else 0}
            n = self.nums(e)
            if n:
                p["n"] = n
            me["powers"].append(p)

        lobby = []
        for d in self.lobby():
            self.card_ids.add(d["card"])
            item = {"pid": d["player_id"], "c": d["card"], "hp": d["hp"], "mh": d.get("max_hp") or 30,
                    "ar": d["armor"], "place": d["place"]}
            if d.get("tier"):
                item["tier"] = d["tier"]
            if d.get("you"):
                item["you"] = 1
            if d.get("mate"):
                item["mate"] = 1
            if d.get("team"):
                item["team"] = d["team"]
            lobby.append(item)

        return {
            "round": self.round,
            "phase": self.phase,
            "me": me,
            "opp": self.hero_c(self.hero_of(bob)),
            "opp_pid": loc.get("NEXT_OPPONENT_PLAYER_ID") or None,
            "top": get(bp, "PLAY", MINIONS if self.phase == "combat" else SHOP_TYPES),
            "board": get(lp, "PLAY", MINIONS),
            "hand": get(lp, "HAND", CARD_TYPES),
            "extras": get(lp, "PLAY", EXTRAS),
            "lobby": lobby,
        }

    def emit(self, caption: str, hl: dict | None = None, force: bool = False):
        if self.local is None or self.round < 1:
            return
        s = self.state()
        delta = {k: v for k, v in s.items() if self.prev.get(k) != v}
        if not (delta or force or hl):
            return
        f = {"t": caption, "s": delta}
        if hl:
            f["hl"] = hl
        self.frames.append(f)
        self.frame_rounds.append(self.round)
        self.prev = s

    def flush_choice(self):
        c, self.pending_choice = self.pending_choice, None
        if c is None or self.local is None:
            return
        src = self.p.entities.get(int(c.source)) if str(c.source).isdigit() else None
        src_card = src.card_id if src else c.source
        for e in c.options:
            self.card_ids.add(e.card_id)
        names = ", ".join(self.db.name(e.card_id, e.name) for e in c.chosen) or "?"
        title = "Choose your hero" if c.type == "MULLIGAN" else "Choose"
        prev_round, self.round = self.round, max(self.round, 1)
        self.emit(f"{title}: {names}", force=True)
        self.round = prev_round
        if self.frames:
            self.frames[-1]["ch"] = {
                "src": src_card if src_card and src_card != "GameEntity" else None,
                "opts": [e.card_id for e in c.options],
                "optn": [self.nums(e) for e in c.options],
                "pick": [c.options.index(e) for e in c.chosen if e in c.options],
            }

    # ------------------------------------------------------------------ #
    # captions
    # ------------------------------------------------------------------ #
    def n(self, e: Entity | None) -> str:
        return self.db.name(e.card_id, e.name) if e is not None else "?"

    def whose(self, e: Entity | None) -> str:
        if e is None:
            return ""
        if e.get("CONTROLLER") != self.lpid():
            return "Their "
        cur = self.hero_of(self.local)
        if self.phase == "combat" and cur is not None and cur.get("PLAYER_ID") != self.my_pid():
            return "Teammate's "
        return "Your "

    def caption(self, b: Block) -> str:
        act = b.data.get("act")
        if act:
            k, t = act["kind"], b.target or (act["gained"][0] if act["gained"] else None)
            return {
                "buy": f"Buy {self.n(t)}",
                "sell": f"Sell {self.n(t)}",
                "reroll": "Refresh the tavern",
                "freeze": "Freeze / unfreeze the tavern",
                "upgrade": f"Upgrade tavern to tier {self.status()['tier']}",
                "hero_power": f"Hero power: {self.n(b.entity)}" + (f" → {self.n(b.target)}" if b.target else ""),
                "play": f"Play {self.n(b.entity)}" + (f" → {self.n(b.target)}" if b.target else ""),
            }.get(k, self.n(b.entity))
        if b.type == "ATTACK" and b.data.get("ended"):
            return "Attack resolves"
        if b.type == "ATTACK":
            return f"{self.whose(b.entity)}{self.n(b.entity)} attacks {self.whose(b.target).lower()}{self.n(b.target)}"
        if b.type == "DEATHS":
            return "Minions die"
        if b.type == "TRIGGER":
            return f"{self.whose(b.entity)}{self.n(b.entity)} triggers" if b.entity and b.entity.get("CARDTYPE") == "MINION" \
                else f"{self.n(b.entity)} triggers"
        return f"{self.n(b.entity)}"

    def phase_caption(self) -> str:
        return f"Round {self.round} — {'combat' if self.phase == 'combat' else 'recruit'}"

    # ------------------------------------------------------------------ #
    # listener overrides
    # ------------------------------------------------------------------ #
    def on_tag(self, e, tag, old, new, created):
        if created and tag == "ZONE" and new == "SETASIDE" and self.phase == "combat":
            self.setaside_new.append(e.id)
        if tag == "ZONE":
            if new in ("PLAY", "HAND"):
                self.live.add(e.id)
            else:
                self.live.discard(e.id)
        super().on_tag(e, tag, old, new, created)

    def mate_pid(self):
        loc = self.local
        pid = loc.get("BACON_DUO_TEAMMATE_PLAYER_ID") if loc else None
        return pid or next((d["player_id"] for d in self.lobby() if d.get("mate")), None)

    def end_combat(self):
        """Duos: at combat start the client gets set-aside copies of the fighters' warbands,
        each a hero copy followed by its minions. Keep the teammate's: it is the only view
        of your partner's board in your log (their tavern and hand are never sent)."""
        ids, self.setaside_new = sorted(self.setaside_new), []
        mp = self.mate_pid() if self.duos else None
        if mp and self.phase == "combat":
            board, on, last, hero = [], False, None, None
            for eid in ids:
                e = self.p.entities[eid]
                ct = e.get("CARDTYPE")
                if ct == "HERO":
                    if on:
                        break
                    on = e.get("PLAYER_ID") == mp
                    hero, last = (e if on else None), eid
                elif on and ct == "MINION":
                    if last is not None and eid - last > 8:
                        break  # left the snapshot burst
                    board.append(self.mini(e))
                    last = eid
            if hero is not None:
                self.card_ids.add(hero.card_id)
                self.mate_boards[self.round] = {"round": self.round, "c": hero.card_id, "board": board}
        super().end_combat()

    def on_turn(self, turn: int):
        self.flush_choice()
        self.emit(self.phase_caption())
        super().on_turn(turn)
        self.emit(self.phase_caption() + " begins", force=True)

    def _frame_depth(self) -> int:
        return 1 if self.phase == "combat" else 0

    def on_block_start(self, b: Block):
        if b.depth == 0:
            self.flush_choice()
            self.emit(self.phase_caption())
        super().on_block_start(b)

    def on_attack(self, b: Block):
        super().on_attack(b)
        if b.entity is not None:
            self.emit(self.caption(b), hl={"att": b.entity.id, "def": b.target.id if b.target else None})

    def internal(self, b: Block) -> bool:
        """Bookkeeping blocks of the game engine (player/game entities, enchantments,
        hidden helper cards) that make no sense as a replay step."""
        e = b.entity
        if e is None or e is self.p.game_entity and b.type != "DEATHS":
            return True
        ct = e.get("CARDTYPE")
        if ct in ("PLAYER", "GAME", "ENCHANTMENT") or e in self.p.players.values():
            return True
        return b.type == "TRIGGER" and (e.card_id or "").startswith("TB_BaconShop") \
            and ct not in ("MINION", "HERO", "HERO_POWER")

    def on_block_end(self, b: Block):
        b.data["ended"] = True
        cap = self.caption(b)
        super().on_block_end(b)
        if b.depth <= self._frame_depth() and not (b.data.get("act") is None and self.internal(b)):
            self.emit(cap)

    def on_chosen(self, c: Choice):
        super().on_chosen(c)
        if c in self.choices:
            self.flush_choice()
            self.pending_choice = c

    # ------------------------------------------------------------------ #
    def run(self, lines) -> dict:
        result = super().run(lines)
        self.flush_choice()
        self.emit("Game over", force=True)
        # partner's warband going into each combat, shown from the start of that round
        for r, mb in sorted(self.mate_boards.items()):
            i = next((i for i, fr in enumerate(self.frame_rounds) if fr == r), None)
            if i is not None:
                self.frames[i]["s"]["mate"] = mb
        place = result.get("placement")
        if self.frames:
            self.frames[-1]["t"] = f"Game over — {place}. place" if place else "Game over"
        return result

    def replay(self, meta: dict) -> dict:
        mism = self.stat_mismatches()
        cards = {}
        for cid in sorted(self.card_ids):
            info = self.db.get(cid)
            if not cid:
                continue
            c = {"name": info.get("name") or cid}
            for k in ("tier", "races", "text", "stats", "type", "img", "golden", "src",
                      "tpl", "nums", "builder", "cls", "art"):
                if info.get(k):
                    c[k] = info[k]
            base = self.db.base_of(cid)
            if base:
                c["base"] = base
            if cid in mism:
                c["seen"] = mism[cid]["in_game"]
            cards[cid] = c
        return {**meta, "cards": cards, "frames": self.frames}
