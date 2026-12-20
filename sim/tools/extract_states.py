"""Extract per-round lobby states from archived games, for the engine (M7: real games).

    python3 sim/tools/extract_states.py            # all games in data/games
    python3 sim/tools/extract_states.py <game_id>

Reads data/games/<id>/game.json (the parser's output) and writes
sim/data/states/<id>.json:
  {game, duos, complete, place, rounds: [
     {round, me: {...}, mate: {...} | null, teams: [{team, hp, armor, alive, players: [...]}]}]}
Each player: {name, hero, tier, board: [minion] | null, seen: round the board is from}.
`me` adds gold_max, gold_left, hand (card ids) and the board at the end of the shop phase.
`hand_extra`: cards in hand at the start of the shop phase beyond the previous round's
end-of-turn hand, as far as the actions up to the round's first decision show them
(gains and passes received before it; the first decision's own card if it plays or
passes a card the previous hand didn't have). Later Discover picks etc. aren't included.
`shop0`: the first shop the round showed (card ids; `shop0_stats` their [atk, hp]); `gold0`: gold before the first
action; `actions`: the round's actions in order ({kind, card: target card id or null,
name}; kinds as the parser logs them: buy, sell, play, reroll, upgrade, freeze, pass, ...).
A minion: {card, atk, hp, golden, kw: [taunt, shield, reborn, windfury, venom]}.

What the log shows of other players (facts of the data, not guesses):
- The teammate's and opponents' boards are only seen when they fight in a combat stage
  (the board at the start of that stage). Otherwise the last seen board is kept, with
  `seen` saying how old it is; null if never seen.
- Opponent hands, gold and shops aren't in the log.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GAMES = ROOT / "data" / "games"
OUT = ROOT / "sim" / "data" / "states"


def hero_id(card: str) -> str:
    """Base hero for a skin (BG24_HERO_100_SKIN_E -> BG24_HERO_100)."""
    return re.sub(r"_SKIN_[A-Z0-9]+$", "", card or "")


def minion(m: dict) -> dict:
    return {"card": m["card"], "atk": m["atk"], "hp": m["hp"],
            "golden": bool(m.get("golden")), "kw": m.get("kw", [])}


def extract(game_dir: Path) -> dict | None:
    g = json.loads((game_dir / "game.json").read_text())
    duos = g.get("game_type") == "GT_BATTLEGROUNDS_DUO"
    seen: dict[str, tuple[int, list]] = {}  # player name -> (round, board at stage start)
    rounds = []
    rounds_raw: list[dict] = []
    for r in g["rounds"]:
        n = r["round"]
        lobby = r.get("lobby") or []
        me = next((p for p in lobby if p.get("you")), None)
        if me is None or "end_of_turn" not in r:
            continue
        # boards seen in this round's combat (they are the end-of-shop boards of this round)
        combat = r.get("combat") or {}
        stages = combat.get("stages") or []
        if not stages and combat.get("their_board") is not None and combat.get("opponent"):
            stages = [{"them": combat["opponent"], "their_board": combat["their_board"]}]
        for st in stages:
            for side, board in (("you", "your_board"), ("them", "their_board")):
                who = (st.get(side) or {}).get("name")
                if who and st.get(board) is not None and who not in [k for k, (rr, _) in seen.items() if rr == n]:
                    seen[who] = (n, [minion(m) for m in st[board]])
        eot = r["end_of_turn"]

        def player(p: dict) -> dict:
            s = seen.get(p["name"])
            return {"name": p["name"], "hero": hero_id(p["card"]), "tier": p.get("tier", 1),
                    "board": s[1] if s else None, "seen": s[0] if s else None}

        mate = next((p for p in lobby if p.get("mate")), None)
        teams = []
        for t in sorted({p["team"] for p in lobby if "team" in p}):
            ps = [p for p in lobby if p.get("team") == t]
            teams.append({
                "team": t,
                "hp": max(p["hp"] for p in ps),
                "armor": max(p.get("armor", 0) for p in ps),
                "alive": max(p["hp"] for p in ps) > 0,
                "mine": any(p.get("you") for p in ps),
                "players": [player(p) for p in ps if not p.get("you") and not p.get("mate")],
            })
        acts = r.get("actions") or []
        # cards in hand at the start of the shop phase beyond last round's end-of-turn hand
        # (Timewarp picks, combat gains, passes received), up to the round's first decision:
        # gains and received passes logged before it, and the first decision's own card if
        # it plays or passes a card the previous hand didn't have
        by_name = {}
        for ref_id, ref in (g.get("card_reference") or {}).items():
            by_name.setdefault(ref.get("name"), ref_id)
        for m in r.get("board", []) + r.get("hand", []):
            by_name[m["name"]] = m["card"]
        prev_hand = [m["name"] for m in (rounds_raw[-1].get("hand", []) if rounds_raw else [])]
        extra = []
        for a in acts:
            k = a["kind"]
            if k in ("gain", "received_pass"):
                extra += [m["card"] for m in a.get("gained", [])]
                continue
            if k in ("play", "pass"):
                nm = a.get("card") if k == "play" else (a.get("target") or {}).get("name")
                gained_names = {m["name"] for a2 in acts if a2["kind"] in ("gain", "received_pass")
                                for m in a2.get("gained", []) if m["card"] in extra}
                if nm not in prev_hand and nm not in gained_names and by_name.get(nm):
                    extra.append(by_name[nm])
            if k != "shop":
                break
        rounds_raw.append(r)
        shop0 = next((a["cards"] for a in acts if a["kind"] == "shop"), [])
        gold0 = next((a["gold_before"] for a in acts if "gold_before" in a), None)
        rounds.append({
            "round": n,
            "shop0": [c["card"] for c in shop0],
            "shop0_stats": [[c.get("atk") or 0, c.get("hp") or 0] for c in shop0],
            "gold0": gold0,
            "hand_extra": extra,
            "actions": [{"kind": a["kind"], "card": (a.get("target") or {}).get("card"), "name": a.get("card")}
                        for a in acts if a["kind"] != "shop"],
            "me": {"name": me["name"], "hero": hero_id(me["card"]), "tier": eot["tier"],
                   "gold_max": eot.get("gold_max", 0), "gold_left": eot.get("gold_left", 0),
                   "hp": eot["hp"], "armor": eot.get("armor", 0),
                   "board": [minion(m) for m in r.get("board", [])],
                   "hand": [m["card"] for m in r.get("hand", [])]},
            "mate": player(mate) if mate else None,
            "teams": teams,
        })
    if not rounds:
        return None
    return {"game": g["game_id"], "duos": duos, "complete": bool(g.get("complete")),
            "place": g.get("placement"), "hero": hero_id(g["hero"]["card"]), "rounds": rounds}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    ids = sys.argv[1:] or sorted(p.name for p in GAMES.iterdir() if (p / "game.json").exists())
    for gid in ids:
        st = extract(GAMES / gid)
        if st is None:
            print(f"{gid}: no rounds")
            continue
        (OUT / f"{gid}.json").write_text(json.dumps(st, indent=0))
        known = sum(1 for r in st["rounds"] for t in r["teams"] if not t["mine"]
                    for p in t["players"] if p["board"] is not None)
        total = sum(1 for r in st["rounds"] for t in r["teams"] if not t["mine"] for p in t["players"])
        mate = sum(1 for r in st["rounds"] if r["mate"] and r["mate"]["board"] is not None)
        print(f"{gid}: {len(st['rounds'])} rounds, place {st['place']}, opponent boards known "
              f"{known}/{total}, teammate board known {mate}/{len(st['rounds'])}")


if __name__ == "__main__":
    main()
