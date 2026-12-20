"""Export Battlegrounds card data from the installed client for the sim engine.

    .venv/bin/python sim/tools/export_cards.py

Writes sim/data/cards_bg.json, and keeps a copy of every client version's export in
sim/data/cards/<version>.json (the previous one too, if it wasn't kept yet), so that
`cargo run --release --bin patch` (in sim/engine) can report what a patch changed:
  {"version": <client build>, "cards": {card_id: {...}}}
Each card has: dbf, name, type, tier, atk, hp, cost, races, text, nums (script data),
golden_id / base_id, flags (pool, spell_pool, duos_only) and "tags": {TAG_NAME: value}
(every non-zero tag, named via python-hearthstone's GameTag enum).
Only Battlegrounds-related cards are kept (ids starting BG/TB_Bacon/EBG_, plus anything
the pool cards reference as golden/base versions).
"""
from __future__ import annotations

import collections
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from hearthstone.enums import GameTag  # noqa: E402

from hsbg.client import DATA_OSX, _unitypy, game_version  # noqa: E402

OUT = ROOT / "sim" / "data" / "cards_bg.json"
ARCHIVE = ROOT / "sim" / "data" / "cards"
LIB = ROOT / "data" / "client" / "cards.json"  # names/types/races already resolved by hsbg


def tag_name(i: int) -> str:
    try:
        return GameTag(i).name
    except ValueError:
        return f"TAG_{i}"


def main():
    U = _unitypy()
    env = U.load(str(DATA_OSX / "dbf.unity3d"))
    cont = env.container
    recs = cont["Assets/Game/DBF-Asset/CARD.asset"].read_typetree()["Records"]
    tags: dict[int, dict[int, int]] = collections.defaultdict(dict)
    for t in cont["Assets/Game/DBF-Asset/CARD_TAG.asset"].read_typetree()["Records"]:
        tags[t["m_cardId"]][t["m_tagId"]] = t["m_tagValue"]
    lib = json.loads(LIB.read_text())

    out = {}
    for r in recs:
        cid = r["m_noteMiniGuid"] or ""
        if not cid.startswith(("BG", "TB_Bacon", "EBG_")):
            continue
        tg = tags.get(r["m_ID"], {})
        base = lib.get(cid, {})
        named = {tag_name(k): v for k, v in sorted(tg.items()) if v}
        d = {
            "dbf": r["m_ID"],
            "name": base.get("name") or (r["m_name"]["m_locValues"] or [""])[0],
            "type": base.get("type"),
            "tier": tg.get(GameTag.TECH_LEVEL.value),
            "atk": tg.get(GameTag.ATK.value, 0),
            "hp": tg.get(GameTag.HEALTH.value, 0),
            "cost": tg.get(GameTag.COST.value, 0),
            "races": base.get("races", []),
            "text": base.get("tpl", ""),
            "nums": base.get("nums", []),
            "pool": bool(tg.get(GameTag.IS_BACON_POOL_MINION.value)),
            "spell_pool": bool(tg.get(GameTag.IS_BACON_POOL_SPELL.value)),
            "duos_only": bool(tg.get(GameTag.IS_BACON_DUOS_EXCLUSIVE.value)),
            "tags": named,
        }
        for k in ("golden_id", "base_id"):
            if base.get(k):
                d[k] = base[k]
        out[cid] = d

    OUT.parent.mkdir(parents=True, exist_ok=True)
    ARCHIVE.mkdir(parents=True, exist_ok=True)
    version = game_version()
    if OUT.exists():  # keep the previous export before replacing it
        prev = json.loads(OUT.read_text()).get("version")
        if prev and prev != version and not (ARCHIVE / f"{prev}.json").exists():
            (ARCHIVE / f"{prev}.json").write_bytes(OUT.read_bytes())
    text = json.dumps({"version": version, "cards": out}, ensure_ascii=False, indent=0)
    OUT.write_text(text)
    (ARCHIVE / f"{version}.json").write_text(text)
    pool = [c for c in out.values() if c["pool"] and c["type"] == "MINION"]
    spells = [c for c in out.values() if c["spell_pool"]]
    print(f"{len(out)} BG cards → {OUT}  (pool minions {len(pool)}, pool spells {len(spells)}, "
          f"duos-only {sum(c['duos_only'] for c in pool)})")
    if len(list(ARCHIVE.glob("*.json"))) > 1:
        print("Patch report: cd sim/engine && cargo run --release --bin patch")


if __name__ == "__main__":
    main()
