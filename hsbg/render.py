"""Render an extracted game (dict from BGExtractor.result) as compact Markdown."""
from __future__ import annotations


def card(c: dict | None) -> str:
    if not c:
        return "?"
    s = ("Golden " if c.get("golden") else "") + c["name"]
    if "atk" in c:
        s += f" {c['atk']}/{c['hp']}"
    if c.get("kw"):
        s += " [" + ",".join(c["kw"]) + "]"
    return s


def cards(lst) -> str:
    return ", ".join(card(c) for c in lst) if lst else "(empty)"


def ordinal(n) -> str:
    if not n:
        return "?"
    return f"{n}{'th' if 10 <= n % 100 <= 20 else {1: 'st', 2: 'nd', 3: 'rd'}.get(n % 10, 'th')}"


def hero_line(h: dict) -> str:
    s = f"{h['name']} {h['hp']}hp"
    if h.get("armor"):
        s += f"+{h['armor']}a"
    if h.get("tier"):
        s += f" T{h['tier']}"
    return s


def action_line(a: dict) -> str:
    k = a["kind"]
    if k == "shop":
        return "Shop: " + cards(a["cards"])
    gold = ""
    if a.get("gold_before") is not None and a.get("gold_after") is not None and a["gold_before"] != a["gold_after"]:
        gold = f" ({a['gold_before']}→{a['gold_after']}g)"
    tgt = card(a["target"]) if a.get("target") else ""
    if k == "buy":
        s = f"BUY {tgt}"
    elif k == "sell":
        s = f"SELL {tgt}"
    elif k == "reroll":
        s = "REROLL"
    elif k == "freeze":
        s = "FREEZE"
    elif k == "upgrade":
        s = f"UPGRADE tavern → T{a.get('tier_after', '?')}"
    elif k == "hero_power":
        s = f"HERO POWER {a.get('card', '')}" + (f" → {tgt}" if tgt else "")
    elif k == "play":
        s = f"PLAY {a.get('card', '')}" + (f" → {tgt}" if tgt else "")
    elif k == "pass":
        s = f"PASS {tgt} → teammate"
    elif k == "received_pass":
        return f"Received from teammate: {tgt}"
    elif k == "gain":
        src = f" (from {a['card']})" if a.get("card") else ""
        return f"Got{src}: {cards(a.get('gained'))}"
    else:
        s = f"{k.upper()} {a.get('card', '')}" + (f" → {tgt}" if tgt else "")
    extra = []
    gained = [g for g in a.get("gained", []) if not (k == "buy" and a.get("target") and g["name"] == a["target"]["name"] and len(a["gained"]) == 1)]
    if gained:
        extra.append("got " + cards(gained))
    return s + gold + ("; " + "; ".join(extra) if extra else "")


def render(g: dict, game_id: str) -> str:
    out = []
    hero = g.get("hero") or {}
    title = f"# BG game {game_id} · {hero.get('name', '?')} · {ordinal(g.get('placement'))} place"
    if not g.get("complete"):
        title += " (INCOMPLETE LOG)"
    out.append(title)
    meta = [f"Mode: {g.get('game_type')}", f"Rounds: {g.get('rounds_played')}"]
    if g.get("anomaly"):
        meta.append(f"Anomaly: {g['anomaly']}")
    if g.get("tribes_seen_in_shop"):
        meta.append("Tribes seen in shop: " + ", ".join(g["tribes_seen_in_shop"]))
    out.append(" · ".join(meta))
    hc = g.get("hero_choice")
    if g.get("teammate"):
        out.append(f"Duos teammate: {hero_line(g['teammate'])} (teams share a leaderboard place)")
    if hc:
        out.append(f"Hero options: {', '.join(o or '?' for o in hc['options'])} → picked {', '.join(c or '?' for c in hc['chosen']) or '?'}")
    out.append("")
    out.append("Final board: " + cards(g.get("final_board")))
    out.append("")

    choices_by_round: dict = {}
    for c in g.get("choices", []):
        choices_by_round.setdefault(c.get("round"), []).append(c)

    for R in g.get("rounds", []):
        e = R.get("end_of_turn", {})
        head = f"## Round {R['round']}"
        bits = []
        if e.get("tier"):
            bits.append(f"T{e['tier']}")
        if e.get("gold_max") is not None:
            bits.append(f"{e['gold_max']} gold (unspent {e.get('gold_left')})")
        if e.get("hp") is not None:
            bits.append(f"HP {e['hp']}" + (f"+{e['armor']}a" if e.get("armor") else ""))
        out.append(head + (" — " + ", ".join(bits) if bits else ""))
        for a in R.get("actions", []):
            out.append("- " + action_line(a))
        for c in choices_by_round.get(R["round"], []):
            src = f" from {c['source']}" if c.get("source") else ""
            out.append(f"- CHOICE{src}: {', '.join(o or '?' for o in c['options'])} → {', '.join(x or '?' for x in c['chosen']) or '?'}")
        if "hand" in R and R["hand"]:
            out.append(f"Hand at end of turn: {cards(R['hand'])}")
        if "board" in R:
            out.append(f"Board at end of turn: {cards(R['board'])}")
        C = R.get("combat")
        if C:
            opp = C.get("opponent")
            who = hero_line(opp) if opp else "?"
            res = C.get("result", "?").upper()
            dmg = ""
            if C.get("damage_taken"):
                dmg = f", took {C['damage_taken']}"
            elif C.get("damage_dealt"):
                dmg = f", dealt {C['damage_dealt']}"
            if C.get("stages"):  # Duos: teammates fight one after another
                out.append(f"Team combat: **{res}**{dmg}")
                for i, st in enumerate(C["stages"], 1):
                    mine = (st.get("you") or {}).get("name", "?")
                    out.append(f"  Stage {i}: {mine} vs {hero_line(st['them']) if st.get('them') else '?'}")
                    out.append(f"    {mine}'s board: {cards(st.get('your_board'))}")
                    out.append(f"    Their board: {cards(st.get('their_board'))}")
            else:
                out.append(f"Combat vs {who}: **{res}**{dmg}")
                out.append(f"  Their board: {cards(C.get('their_board'))}")
                if C.get("your_board") and C.get("your_board") != R.get("board"):
                    out.append(f"  Your board at combat start: {cards(C['your_board'])}")
        if R.get("lobby"):
            out.append("Lobby: " + "; ".join(
                f"{d['place']}. {'**YOU** ' if d.get('you') else '(mate) ' if d.get('mate') else ''}{hero_line(d)}" for d in R["lobby"]))
        out.append("")

    mism = g.get("stat_mismatches") or {}
    if mism:
        out.append("## ⚠ Stats differ from the card library")
        out.append("Lowest stats seen in this game's tavern vs. the official card library. Either the library "
                   "text below is outdated (trust the in-game stats) or every copy was buffed in the tavern.")
        for cid, m in mism.items():
            out.append(f"- {m['name']}: in game {m['in_game']}, library {m['library']}")
        out.append("")

    ref = g.get("card_reference") or {}
    rows = [(v.get("name", cid), v) for cid, v in ref.items()
            if v.get("type") in ("MINION", "BATTLEGROUND_SPELL", "BATTLEGROUND_TRINKET", "HERO_POWER", "BATTLEGROUND_ANOMALY") and v.get("text")]
    if rows:
        out.append("## Card reference")
        seen = set()
        for name, v in sorted(rows, key=lambda x: (x[1].get("tier", 9), x[0])):
            if name in seen:
                continue
            seen.add(name)
            tier = f"T{v['tier']} " if v.get("tier") else ""
            tribes = "/".join(v.get("races", []))
            stats = f" {v['stats']}" if v.get("stats") else ""
            warn = " ⚠ library stats may be outdated, see above" if any(m["name"] == name for m in mism.values()) else ""
            out.append(f"- **{name}** ({tier}{tribes}{stats}): {v['text']}{warn}")
    return "\n".join(out) + "\n"
