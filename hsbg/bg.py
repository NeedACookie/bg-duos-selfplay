"""Battlegrounds-specific extraction: turns the entity/tag stream of one game
into rounds, shop actions, boards, combats and lobby state.

Conventions (from how Battlegrounds is represented in Power.log):
  * The game has two Player entities: you (non-zero GameAccountId) and the
    tavern/"Bob" player, which owns the shop and, during combat, your opponent.
  * GameEntity TURN: odd = recruit (shop) phase, even = combat; round = (TURN+1)//2.
  * Your tier is PLAYER_TECH_LEVEL on your hero; placement is PLAYER_LEADERBOARD_PLACE.
"""
from __future__ import annotations

from .cards import CardDB
from .powerlog import Block, Choice, Entity, GameParser, Listener

KEYWORDS = {
    "TAUNT": "taunt", "DIVINE_SHIELD": "shield", "REBORN": "reborn",
    "POISONOUS": "poison", "VENOMOUS": "venom", "WINDFURY": "windfury",
    "MEGA_WINDFURY": "mega-windfury", "STEALTH": "stealth",
}
MINIONS = {"MINION"}
SHOP_TYPES = {"MINION", "BATTLEGROUND_SPELL", "SPELL"}
CARD_TYPES = {"MINION", "BATTLEGROUND_SPELL", "SPELL", "BATTLEGROUND_TRINKET", "BATTLEGROUND_QUEST_REWARD"}
ACTION_PATTERNS = [
    ("DragBuy", "buy"), ("DragSell", "sell"), ("Reroll", "reroll"), ("Refresh", "reroll"),
    ("TechUp", "upgrade"), ("LockAll", "freeze"), ("Freeze", "freeze"),
]


class BGExtractor(Listener):
    def __init__(self, db: CardDB):
        self.db = db
        self.p = GameParser(self)
        self.phase = "pregame"
        self.round = 0
        self.rounds: dict[int, dict] = {}
        self.choices: list[Choice] = []
        self.action: dict | None = None
        self.combat: dict | None = None
        self.dmg_window: dict[int, int] | None = None
        self.pending: dict | None = None  # combat awaiting damage resolution
        self.last_shop: tuple = ()
        self.place_seq: dict[int, int] = {}
        self.lb_ids: set[int] = set()
        self.shop_seen: set[int] = set()
        self.shop_stats: dict[str, tuple[int, int]] = {}  # card id -> lowest stats seen fresh in tavern  # hero entities that carry a leaderboard place
        self.complete = False
        self._local: Entity | None = None
        self._teams: dict | None = None
        self.home_hero_id: int | None = None  # your own hero (Duos swaps HERO_ENTITY in combat)
        self.cards_seen: set[str] = set()
        self.incoming_pass: set[int] = set()  # Duos: cards your teammate passed to you

    # ------------------------------------------------------------------ #
    # identity helpers
    # ------------------------------------------------------------------ #
    @property
    def local(self) -> Entity | None:
        if self._local is None:
            humans = [p for p in self.p.players.values() if p.account_hi]
            if len(humans) == 1:
                self._local = humans[0]
            else:  # fall back to whoever received the hero choice
                for c in self.choices:
                    p = self.p.names.get(c.player)
                    if p:
                        self._local = p
                        break
        return self._local

    @property
    def bob(self) -> Entity | None:
        loc = self.local
        others = [p for p in self.p.players.values() if p is not loc]
        return others[0] if len(others) == 1 else None

    @property
    def duos(self) -> bool:
        return "DUO" in str(self.p.meta.get("GameType", ""))

    def lpid(self):
        return self.local.player_id if self.local else None

    def hero_of(self, player: Entity | None) -> Entity | None:
        if player is None:
            return None
        hid = player.get("HERO_ENTITY")
        return self.p.entities.get(hid) if hid else None

    def my_hero(self) -> Entity | None:
        if self.home_hero_id and self.home_hero_id in self.p.entities:
            return self.p.entities[self.home_hero_id]
        return self.hero_of(self.local)

    def my_pid(self):
        h = self.my_hero()
        return h.get("PLAYER_ID") if h else None

    def eff_hp_by_pid(self) -> dict:
        """Effective health (health - damage + armor) per hero PLAYER_ID, read from the
        newest hero entity of each player (Duos creates fresh hero copies every combat)."""
        out: dict = {}
        for e in self.p.entities.values():
            pid = e.get("PLAYER_ID")
            if e.get("CARDTYPE") != "HERO" or not pid or not e.get("HEALTH"):
                continue
            if pid not in out or e.id > out[pid][0]:
                out[pid] = (e.id, e.get("HEALTH") - e.get("DAMAGE") + e.get("ARMOR"))
        home = self.my_hero()
        if home is not None and home.get("PLAYER_ID"):
            out[home.get("PLAYER_ID")] = (home.id, home.get("HEALTH") - home.get("DAMAGE") + home.get("ARMOR"))
        return {pid: v for pid, (_, v) in out.items()}

    def gold(self):
        loc = self.local
        if not loc:
            return None
        return loc.get("RESOURCES") + loc.get("TEMP_RESOURCES") - loc.get("RESOURCES_USED")

    def zone(self, controller, zone, types=CARD_TYPES):
        out = [
            e for e in self.p.entities.values()
            if e.get("CONTROLLER") == controller and e.get("ZONE") == zone
            and e.get("CARDTYPE") in types
        ]
        return sorted(out, key=lambda e: (e.get("ZONE_POSITION"), e.id))

    # ------------------------------------------------------------------ #
    # snapshots
    # ------------------------------------------------------------------ #
    def snap(self, e: Entity) -> dict:
        info = self.db.get(e.card_id)
        self.cards_seen.add(e.card_id)
        d = {"name": info.get("name") or e.name or e.card_id or f"#{e.id}", "card": e.card_id}
        if e.get("CARDTYPE") == "MINION":
            d["atk"] = e.get("ATK")
            d["hp"] = e.get("HEALTH") - e.get("DAMAGE")
        tier = e.get("TECH_LEVEL") or info.get("tier")
        if tier:
            d["tier"] = tier
        if info.get("races"):
            d["tribes"] = info["races"]
        if e.get("PREMIUM") == 1 or e.card_id.endswith("_G") or e.card_id.startswith("TB_BaconUps"):
            d["golden"] = True
        kw = [v for k, v in KEYWORDS.items() if e.get(k)]
        if kw:
            d["kw"] = kw
        if e.get("CARDTYPE") not in ("MINION", 0):
            d["type"] = e.get("CARDTYPE")
        return d

    def hero_snap(self, h: Entity | None) -> dict | None:
        if h is None:
            return None
        self.cards_seen.add(h.card_id)
        return {
            "name": self.db.name(h.card_id, h.name), "card": h.card_id,
            "hp": h.get("HEALTH") - h.get("DAMAGE"), "armor": h.get("ARMOR"),
            "max_hp": h.get("HEALTH"), "tier": h.get("PLAYER_TECH_LEVEL") or None,
        }

    def teams(self) -> dict:
        """Duos: PLAYER_ID -> BACON_DUO_TEAM_ID (set on the lobby heroes and your player)."""
        if self._teams is None or len(self._teams) < 8:
            t = {}
            for e in self.p.entities.values():
                pid, team = e.get("PLAYER_ID"), e.get("BACON_DUO_TEAM_ID")
                if pid and team:
                    t.setdefault(pid, team)
            self._teams = t
        return self._teams

    def lobby(self) -> list[dict]:
        best: dict = {}
        for e in (self.p.entities[i] for i in self.lb_ids):
            if e.get("CARDTYPE") != "HERO" or not e.get("PLAYER_LEADERBOARD_PLACE"):
                continue
            if not e.get("HEALTH"):
                continue  # Duos zeroes hero copies while re-syncing them; real deaths keep HEALTH
            key = e.get("PLAYER_ID") or e.card_id
            if key not in best or self.place_seq.get(e.id, 0) >= self.place_seq.get(best[key].id, 0):
                best[key] = e
        me = self.my_hero()
        my_pid = me.get("PLAYER_ID") if me else None
        out = []
        for key, e in best.items():
            d = self.hero_snap(e)
            d["place"] = e.get("PLAYER_LEADERBOARD_PLACE")
            d["player_id"] = e.get("PLAYER_ID") or None
            if (my_pid and d["player_id"] == my_pid) or (me is not None and e.id == me.id):
                d["you"] = True
            out.append(d)
        if self.duos:
            teams = self.teams()
            mine = teams.get(my_pid)
            for d in out:
                d["team"] = teams.get(d["player_id"])
                if mine and d["team"] == mine and not d.get("you"):
                    d["mate"] = True
            # a team's place is its best member's place; members stay together
            tp = {}
            for d in out:
                tp[d["team"]] = min(tp.get(d["team"], 99), d["place"])
            return sorted(out, key=lambda d: (tp[d["team"]], d["team"] or 0, not d.get("you"), d["place"]))
        return sorted(out, key=lambda d: (d["place"], not d.get("you")))

    def status(self) -> dict:
        loc = self.local
        h = self.hero_snap(self.my_hero()) or {}
        return {
            "tier": h.get("tier"), "hp": h.get("hp"), "armor": h.get("armor"),
            "gold_max": loc.get("RESOURCES") if loc else None, "gold_left": self.gold(),
        }

    def get_round(self, r: int) -> dict:
        if r not in self.rounds:
            self.rounds[r] = {"round": r, "actions": []}
        return self.rounds[r]

    # ------------------------------------------------------------------ #
    # listener callbacks
    # ------------------------------------------------------------------ #
    def on_tag(self, e, tag, old, new, created):
        p = self.p
        if e is p.game_entity:
            if tag == "TURN" and isinstance(new, int) and new > 0:
                self.on_turn(new)
            elif tag == "STATE" and new == "COMPLETE":
                self.complete = True
            elif tag == "PROPOSED_DEFENDER" and new:
                # Attack blocks often log Target=0; the defender arrives here.
                for b in reversed(self.p.blocks):
                    if b.type == "ATTACK":
                        if b.target is None and not b.data.get("attack_done"):
                            b.target = p.entities.get(new)
                            self.on_attack(b)
                        break
            return
        if tag == "DAMAGE_DEALT_TO_HERO_LAST_TURN" and new and self.combat is not None \
                and self.phase == "combat" and e is self.local:
            # set on the player whose hero was hit; Duos updates it per hero copy (X, then
            # 2X), so keep the first value
            self.combat.setdefault("_hit", new)
        if tag == "4784" and new == 1 and e.get("CONTROLLER") == self.lpid():
            # unnamed tag, measured: set on the copy of a card your teammate passed to you,
            # just before it moves to your hand
            self.incoming_pass.add(e.id)
        if tag == "HERO_ENTITY" and new and e is self.local and self.phase != "combat":
            self.home_hero_id = new
        if tag == "PLAYER_LEADERBOARD_PLACE":
            self.place_seq[e.id] = p.seq
            self.lb_ids.add(e.id)
        if self.dmg_window is not None and tag in ("DAMAGE", "ARMOR") and e.get("CARDTYPE") == "HERO":
            o, n = old or 0, new or 0
            delta = (n - o) if tag == "DAMAGE" else (o - n)
            if delta > 0 and not created:
                self.dmg_window[e.id] = self.dmg_window.get(e.id, 0) + delta
        if self.phase == "shop" and tag in ("ZONE", "CONTROLLER") and self.local:
            lp = self.lpid()
            if e.get("CONTROLLER") == lp and e.get("ZONE") == "HAND":
                self.gained(e)
            elif tag == "ZONE" and old in ("PLAY", "HAND") and new not in ("PLAY", "HAND") \
                    and e.get("CONTROLLER") == lp and self.action is not None:
                if e not in self.action["lost"]:
                    self.action["lost"].append(e)

    def on_turn(self, turn: int):
        r = (turn + 1) // 2
        if turn % 2 == 1:  # recruit phase begins
            self.end_combat()
            self.phase, self.round = "shop", r
            self.get_round(r)["turn"] = turn
            self.last_shop = ()
        else:  # combat begins
            self.end_shop()
            self.phase = "combat"
            self.start_combat(r)

    def on_block_start(self, b: Block):
        if self.phase == "combat" and b.type == "ATTACK":
            if b.target is not None:
                self.on_attack(b)
            return
        if self.phase != "shop" or b.depth != 0 or b.entity is None or self.local is None:
            return
        if b.type not in ("PLAY", "POWER", "DECK_ACTION") or b.entity.get("CONTROLLER") != self.lpid():
            return
        if "[DNT]" in self.db.name(b.entity.card_id, b.entity.name or ""):
            return  # internal "do not translate" helper cards (e.g. Update Damage Cap)
        self.finalize_pending()
        self.flush_shop()
        act = {
            "kind": self.classify(b), "block": b.type, "card": b.entity, "target": b.target,
            "gold_before": self.gold(), "gained": [], "lost": [],
            "target_snap": self.snap(b.target) if b.target is not None else None,
        }
        if act["kind"] == "pass":
            act["target_snap"] = self.snap(b.entity)
        b.data["act"] = act
        self.action = act
        self.get_round(self.round)["actions"].append(act)

    def on_attack(self, b: Block):
        """An attack whose attacker and defender are both known."""
        b.data["attack_done"] = True
        if self.combat is None:
            return
        if not self.combat.get("_boards"):
            self.take_combat_boards()
        if self.duos:
            self.duo_stage()
        att, de = b.entity, b.target
        if att is not None:
            # the closing attack decides Duos results: a hero attack = its side won
            self.combat["_last_att"] = (att.get("CARDTYPE"), att.get("CONTROLLER") == self.lpid())
        if len(self.combat["attacks"]) < 300 and att is not None:
            self.combat["attacks"].append({
                "attacker": self.side(att) + " " + self.db.name(att.card_id, att.name),
                "defender": (self.side(de) + " " + self.db.name(de.card_id, de.name)) if de else "?",
            })

    def on_block_end(self, b: Block):
        act = b.data.get("act")
        if act is not None:
            act["gold_after"] = self.gold()
            act["tier_after"] = self.status()["tier"]
            act["gained_snap"] = [self.snap(e) for e in act["gained"] if e.get("CARDTYPE") in CARD_TYPES]
            act["lost_snap"] = [self.snap(e) for e in act["lost"] if e.get("CARDTYPE") in CARD_TYPES]
            self.action = None

    def on_choice(self, c: Choice):
        loc = self.local
        if loc is not None and loc.name and c.player != loc.name:
            return
        c.data["round"] = self.round
        c.data["phase"] = self.phase
        self.choices.append(c)

    # ------------------------------------------------------------------ #
    # phase logic
    # ------------------------------------------------------------------ #
    def classify(self, b: Block) -> str:
        if b.type == "DECK_ACTION":  # Duos: pass a hand card to your teammate
            return "pass"
        cid = b.entity.card_id + " " + b.data.get("effect_card_id", "")
        for pat, kind in ACTION_PATTERNS:
            if pat.lower() in cid.lower():
                return kind
        ct = b.entity.get("CARDTYPE")
        if ct == "HERO_POWER":
            return "hero_power"
        if b.type == "PLAY":
            return "play"
        return "power"

    def gained(self, e: Entity):
        if e.id in self.incoming_pass:
            self.incoming_pass.discard(e.id)
            self.get_round(self.round)["actions"].append(
                {"kind": "received_pass", "card": None, "target": e, "gained": [e], "lost": []})
            return
        if self.action is not None:
            if e not in self.action["gained"]:
                self.action["gained"].append(e)
            return
        acts = self.get_round(self.round)["actions"]
        src = self.p.blocks[0].entity if self.p.blocks else None
        if acts and acts[-1]["kind"] == "gain" and acts[-1]["card"] is src:
            if e not in acts[-1]["gained"]:
                acts[-1]["gained"].append(e)
        else:
            acts.append({"kind": "gain", "card": src, "target": None, "gained": [e], "lost": []})

    def flush_shop(self):
        bob = self.bob
        if bob is None:
            return
        cards = self.zone(bob.player_id, "PLAY", SHOP_TYPES)
        for e in cards:
            if e.id not in self.shop_seen and e.get("CARDTYPE") == "MINION" and e.get("PREMIUM") != 1:
                self.shop_seen.add(e.id)
                a, h = e.get("ATK"), e.get("HEALTH")
                old = self.shop_stats.get(e.card_id)
                self.shop_stats[e.card_id] = (min(a, old[0]), min(h, old[1])) if old else (a, h)
        key = tuple(e.id for e in cards)
        if set(key) - set(self.last_shop):
            self.get_round(self.round)["actions"].append({"kind": "shop", "cards": [self.snap(e) for e in cards]})
        self.last_shop = key

    def end_shop(self):
        if self.phase != "shop":
            return
        self.flush_shop()
        R = self.get_round(self.round)
        lp = self.lpid()
        R["end_of_turn"] = self.status()
        R["board"] = [self.snap(e) for e in self.zone(lp, "PLAY", MINIONS)]
        R["hand"] = [self.snap(e) for e in self.zone(lp, "HAND")]
        R["lobby"] = self.lobby()

    def start_combat(self, r: int):
        self.finalize_pending()
        self.combat = {"attacks": []}
        self.get_round(r)["combat"] = self.combat
        loc = self.local
        if loc is not None and loc.get("NEXT_OPPONENT_PLAYER_ID"):
            self.combat["opponent_player_id"] = loc.get("NEXT_OPPONENT_PLAYER_ID")
        self.dmg_window = {}
        self.combat["_hp0"] = self.eff_hp_by_pid()
        if loc is not None and loc.get("NEXT_OPPONENT_TEAMMATE_PLAYER_ID"):
            self.combat["_opp_mate"] = loc.get("NEXT_OPPONENT_TEAMMATE_PLAYER_ID")

    def take_combat_boards(self):
        C = self.combat
        bob = self.bob
        C["_boards"] = True
        C["_hp0"] = {**self.eff_hp_by_pid(), **C.get("_hp0", {})}
        C["your_board"] = [self.snap(e) for e in self.zone(self.lpid(), "PLAY", MINIONS)]
        if bob is not None:
            C["their_board"] = [self.snap(e) for e in self.zone(bob.player_id, "PLAY", MINIONS)]
            oh = self.hero_of(bob)
            if oh is not None:
                C["opponent"] = self.hero_snap(oh)
                if oh.get("PLAYER_ID") and "opponent_player_id" not in C:
                    C["opponent_player_id"] = oh.get("PLAYER_ID")

    def duo_stage(self):
        """Duos: teammates fight one after another; record each pairing."""
        C, bob = self.combat, self.bob
        mine, theirs = self.hero_of(self.local), self.hero_of(bob)
        key = (mine.card_id if mine else None, theirs.card_id if theirs else None)
        stages = C.setdefault("stages", [])
        if stages and stages[-1]["_key"] == key:
            return
        stages.append({
            "_key": key,
            "you": self.hero_snap(mine), "them": self.hero_snap(theirs),
            "your_board": [self.snap(e) for e in self.zone(self.lpid(), "PLAY", MINIONS)],
            "their_board": [self.snap(e) for e in self.zone(bob.player_id, "PLAY", MINIONS)] if bob else [],
        })

    def side(self, e: Entity) -> str:
        return "you:" if e.get("CONTROLLER") == self.lpid() else "them:"

    def end_combat(self):
        if self.phase != "combat" or self.combat is None:
            return
        C = self.combat
        if not C.get("_boards"):
            self.take_combat_boards()
        bob = self.bob
        C["survivors"] = {
            "you": len(self.zone(self.lpid(), "PLAY", MINIONS)),
            "them": len(self.zone(bob.player_id, "PLAY", MINIONS)) if bob else None,
        }
        self.pending = C
        self.combat = None

    def finalize_pending(self):
        C = self.pending
        if C is None:
            return
        self.pending = None
        window, self.dmg_window = self.dmg_window or {}, None
        me = self.my_hero()
        my_pid = me.get("PLAYER_ID") if me else None
        if C.get("_truncated"):
            C["result"] = "incomplete"
            return
        if self.duos:
            # hero tags are reset and re-synced during Duos combat: compare endpoints
            hp0, hp1 = C.get("_hp0", {}), self.eff_hp_by_pid()
            drop = lambda pid: max(0, hp0.get(pid, 0) - hp1.get(pid, 0)) if pid in hp0 and pid in hp1 else 0
            took = drop(my_pid)
            dealt = max(drop(C.get("opponent_player_id")), drop(C.get("_opp_mate")))
        else:
            per_pid: dict = {}
            for eid, d in window.items():
                pid = self.p.entities[eid].get("PLAYER_ID")
                per_pid[pid] = max(per_pid.get(pid, 0), d)
            took = per_pid.get(my_pid, 0) if my_pid else window.get(me.id, 0) if me else 0
            dealt = per_pid.get(C.get("opponent_player_id"), 0)
        if self.duos and (C.get("_hit") or C.get("_last_att")):
            # Duos, from the log itself: our hero was hit (first DAMAGE_DEALT_TO_HERO_LAST_TURN)
            # → loss; else the closing hero attack's side won; a closing minion attack means
            # both boards died → tie. (Health endpoints misread re-synced hero copies.)
            last = C.get("_last_att")
            if C.get("_hit"):
                C["damage_taken"], C["damage_dealt"], C["result"] = C["_hit"], 0, "loss"
            elif last and last[0] == "HERO":
                C["result"] = "win" if last[1] else "loss"
                C["damage_taken"] = 0 if last[1] else took
                C["damage_dealt"] = dealt if last[1] else 0
            else:
                C["damage_taken"], C["damage_dealt"], C["result"] = 0, 0, "tie"
            return
        C["damage_taken"], C["damage_dealt"] = took, dealt
        if took:
            C["result"] = "loss"
        elif dealt:
            C["result"] = "win"
        else:
            s = C.get("survivors", {})
            if s.get("you") and not s.get("them"):
                C["result"] = "win"
            elif s.get("them") and not s.get("you"):
                C["result"] = "loss"
            else:
                C["result"] = "tie"

    # ------------------------------------------------------------------ #
    # driver / output
    # ------------------------------------------------------------------ #
    def run(self, lines) -> dict:
        self.p.feed_lines(lines)
        if self.phase == "shop":
            self.end_shop()
        elif self.phase == "combat" and self.combat is not None and not self.complete:
            self.combat["_truncated"] = True  # log ends mid-combat
        self.end_combat()
        self.finalize_pending()
        return self.result()

    def result(self) -> dict:
        p, db = self.p, self.db
        loc = self.local
        hero = self.my_hero()
        ge = p.game_entity.tags if p.game_entity else {}

        def ent_name(e):
            return db.name(e.card_id, e.name) if e is not None else None

        hero_opts, choices = None, []
        for c in self.choices:
            item = {
                "round": c.data.get("round"), "phase": c.data.get("phase"), "type": c.type,
                "source": db.name(c.source, c.source) if c.source else None,
                "options": [ent_name(e) for e in c.options],
                "chosen": [ent_name(e) for e in c.chosen],
            }
            for e in c.options + c.chosen:
                self.cards_seen.add(e.card_id)
            if hero_opts is None and c.type == "MULLIGAN":
                hero_opts = item
            else:
                choices.append(item)

        rounds = []
        for r in sorted(self.rounds):
            R = dict(self.rounds[r])
            R["actions"] = [self._act_out(a) for a in R["actions"]]
            if "combat" in R:
                R["combat"] = {k: v for k, v in R["combat"].items() if not k.startswith("_")}
                for st in R["combat"].get("stages", []):
                    st.pop("_key", None)
            rounds.append(R)

        anomaly_dbf = ge.get("BACON_GLOBAL_ANOMALY_DBID")
        anomaly = db.name(db.by_dbf_id(anomaly_dbf), str(anomaly_dbf)) if anomaly_dbf else None
        lp = self.lpid()
        final_board = [self.snap(e) for e in self.zone(lp, "PLAY", MINIONS)] if lp else []
        if self.duos and rounds and rounds[-1].get("board") is not None:
            final_board = rounds[-1]["board"]  # PLAY may hold the teammate's combat copies
        if not final_board and rounds and rounds[-1].get("board"):
            final_board = rounds[-1]["board"]

        races = set()
        for R in rounds:
            for a in R["actions"]:
                if a["kind"] == "shop":
                    for c in a["cards"]:
                        races.update(c.get("tribes", []))
        races.discard("All")

        return {
            "game_type": p.meta.get("GameType"),
            "format": p.meta.get("FormatType"),
            "scenario": p.meta.get("ScenarioID"),
            "build": p.meta.get("BuildNumber"),
            "player": loc.name if loc else None,
            "complete": self.complete,
            "hero": self.hero_snap(hero),
            "hero_choice": hero_opts,
            "placement": hero.get("PLAYER_LEADERBOARD_PLACE") if hero else None,
            "playstate": loc.get("PLAYSTATE") if loc else None,
            "anomaly": anomaly,
            "tribes_seen_in_shop": sorted(races),
            "rounds_played": max(self.rounds) if self.rounds else 0,
            "final_board": final_board,
            "final_lobby": self.lobby(),
            "teammate": next((d for d in self.lobby() if d.get("mate")), None),
            "choices": choices,
            "rounds": rounds,
            "stat_mismatches": self.stat_mismatches(),
            "game_entity_bacon_tags": {k: v for k, v in ge.items() if "BACON" in str(k)},
            "parser_warnings": sorted(p.unresolved)[:20],
            "card_reference": {
                cid: db.get(cid) for cid in sorted(self.cards_seen) if cid and db.get(cid)
            },
        }

    def stat_mismatches(self) -> dict:
        """Minions whose lowest stats seen in this game's tavern differ from the card
        library. Either the library is out of date or every copy was buffed in the shop."""
        out = {}
        for cid, (a, h) in sorted(self.shop_stats.items()):
            lib = self.db.get(cid).get("stats")
            if lib and lib != f"{a}/{h}":
                out[cid] = {"name": self.db.name(cid), "in_game": f"{a}/{h}", "library": lib}
        return out

    def _act_out(self, a: dict) -> dict:
        if a["kind"] == "shop":
            return a
        out = {"kind": a["kind"]}
        if a.get("card") is not None:
            out["card"] = self.snap(a["card"])["name"]
        if a.get("target_snap"):
            out["target"] = a["target_snap"]
        elif a.get("target") is not None:
            out["target"] = self.snap(a["target"])
        for k in ("gold_before", "gold_after", "tier_after"):
            if a.get(k) is not None:
                out[k] = a[k]
        keep = lambda e: e.get("CARDTYPE") in CARD_TYPES
        gained = a.get("gained_snap", [self.snap(e) for e in a["gained"] if keep(e)])
        lost = a.get("lost_snap", [self.snap(e) for e in a["lost"] if keep(e)])
        if gained:
            out["gained"] = gained
        if lost:
            out["lost"] = lost
        if a["kind"] == "buy" and "target" not in out and out.get("gained"):
            out["target"] = out["gained"][0]
        return out
