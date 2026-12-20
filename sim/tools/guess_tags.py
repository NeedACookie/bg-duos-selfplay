"""Guess what the client's unnamed (numeric) tags mean, from evidence in the saved logs.

For each numeric tag (one HearthSim has no name for) it collects, over every game:
  * where it appears: entity card types, shop/combat phase, enclosing block type, cards;
  * its values: range, distinct values, share of 0/1;
  * mirrors: how often the value equals a named tag on the same entity at that moment
    (only values outside 0/1 count, so flags don't match everything);
  * references: how often the value is the id of an existing entity, and if so whether
    it equals the entity's own CREATOR / ATTACHED / ... or its own id;
  * neighbours: which named tag changed on the same entity just before it.

It then states a guess with the numbers behind it. Guesses are evidence, not facts:
check one in the raw log before building on it.

    .venv/bin/python sim/tools/guess_tags.py [game_id ...] [--min N]
Writes sim/data/tag_meanings.md (from your own logs; kept local).
"""
from __future__ import annotations

import gzip
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from hsbg.bg import BGExtractor  # noqa: E402
from hsbg.cards import CardDB  # noqa: E402

OUT = ROOT / "sim" / "data" / "tag_meanings.md"
# named tags worth comparing values against (entity refs and stats)
REF_TAGS = ["CREATOR", "ATTACHED", "CONTROLLER", "LAST_AFFECTED_BY", "HERO_ENTITY",
            "COPIED_FROM_ENTITY_ID", "PROPOSED_ATTACKER", "PROPOSED_DEFENDER"]


class Stat:
    def __init__(self):
        self.n = 0
        self.cardtype = Counter()
        self.phase = Counter()
        self.block = Counter()
        self.cards = Counter()
        self.values = Counter()
        self.created = 0
        self.nontrivial = 0           # values outside {0, 1}
        self.mirror = Counter()       # named tag -> times equal (non-trivial values)
        self.is_entity = 0            # value is an existing entity id (non-trivial)
        self.ref = Counter()          # relation of the referenced entity
        self.ref_type = Counter()     # card type of the referenced entity
        self.prev = Counter()         # named tag changed on the same entity just before


class TagSpy(BGExtractor):
    def __init__(self, db, stats):
        super().__init__(db)
        self.stats = stats
        self.last_tag: dict[int, str] = {}
        # (entity, tag, value, tags equal at the time) to re-check when the block ends:
        # some tags are written just before the tag they copy (479 before ATK)
        self._recheck: list = []

    def flush(self):
        for e, tag, v, now in self._recheck:
            st = self.stats[tag]
            later = {t for t, x in e.tags.items() if x == v and not t.isdigit() and t != "ENTITY_ID"}
            for t in now | later:
                st.mirror[t] += 1
        self._recheck.clear()

    def on_block_start(self, b):
        self.flush()
        super().on_block_start(b)

    def on_block_end(self, b):
        self.flush()
        super().on_block_end(b)

    def on_tag(self, e, tag, old, new, created):
        if tag.isdigit():
            self.observe(e, tag, new, created)
        else:
            self.last_tag[e.id] = tag
        super().on_tag(e, tag, old, new, created)

    def observe(self, e, tag, v, created):
        st = self.stats[tag]
        st.n += 1
        st.created += bool(created)
        st.cardtype[str(e.get("CARDTYPE") or "?")] += 1
        st.phase[self.phase] += 1
        st.block[self.p.blocks[-1].type if self.p.blocks else "-"] += 1
        if e.card_id:
            st.cards[e.card_id] += 1
        st.values[v] += 1
        if prev := self.last_tag.get(e.id):
            st.prev[prev] += 1
        if not isinstance(v, int) or v in (0, 1):
            return
        st.nontrivial += 1
        now = {t for t, x in e.tags.items() if x == v and not t.isdigit() and t != "ENTITY_ID"}
        self._recheck.append((e, tag, v, now))
        ref = self.p.entities.get(v)
        if ref is not None:
            st.is_entity += 1
            st.ref_type[str(ref.get("CARDTYPE") or "?")] += 1
            if v == e.id:
                st.ref["own id"] += 1
            for t in REF_TAGS:
                if e.get(t) == v:
                    st.ref[f"= its {t}"] += 1


def pct(a, b):
    return f"{100 * a / b:.0f}%" if b else "-"


def top(c: Counter, k=4, total=None):
    total = total or sum(c.values())
    return ", ".join(f"{x} {pct(n, total)}" for x, n in c.most_common(k))


def guess(st: Stat) -> str:
    when = st.prev.most_common(1)
    after = f"; usually right after {when[0][0]} ({pct(when[0][1], st.n)})" if when and when[0][1] >= 0.4 * st.n else ""
    return _guess(st) + after


def _guess(st: Stat) -> str:
    vals = [v for v in st.values if isinstance(v, int)]
    flag = all(v in (0, 1) for v in vals)
    if st.nontrivial >= 5:
        if st.mirror:
            t, n = st.mirror.most_common(1)[0]
            if n >= 0.75 * st.nontrivial:
                return f"copy of **{t}** (equal in {pct(n, st.nontrivial)} of non-0/1 values)"
        if st.is_entity >= 0.9 * st.nontrivial:
            rel = st.ref.most_common(1)
            how = f"; usually {rel[0][0]} ({pct(rel[0][1], st.nontrivial)})" if rel and rel[0][1] >= 0.5 * st.nontrivial else ""
            return f"**entity reference** (points at a {st.ref_type.most_common(1)[0][0]} {pct(st.ref_type.most_common(1)[0][1], st.is_entity)}{how})"
    if flag:
        return "**flag** (0/1)"
    lo, hi = (min(vals), max(vals)) if vals else (None, None)
    return f"**number** {lo}..{hi}, {len(st.values)} distinct"


def games(ids):
    out = sorted((ROOT / "data" / "games").glob("*/game.json"))
    return [g.parent for g in out if not ids or g.parent.name in ids]


def main():
    args = sys.argv[1:]
    min_n = 20
    if "--min" in args:
        i = args.index("--min")
        min_n = int(args[i + 1])
        del args[i:i + 2]
    db = CardDB(ROOT / "data" / "cards")
    stats: dict[str, Stat] = defaultdict(Stat)
    names = []
    for g in games(args):
        meta = json.loads((g / "game.json").read_text())
        with gzip.open(g / "power.log.gz", "rt", encoding="utf-8", errors="replace") as fh:
            lines = fh.readlines()
        pos = 0
        for seg in meta.get("segments") or [{"lines": len(lines)}]:
            spy = TagSpy(db, stats)
            spy.run(lines[pos:pos + seg["lines"]])
            spy.flush()
            pos += seg["lines"]
        names.append(g.name)
        print(f"{g.name}: {sum(s.n for s in stats.values())} numeric tag changes so far")

    rows = sorted(((t, s) for t, s in stats.items() if s.n >= min_n), key=lambda x: -x[1].n)
    md = [f"# Guessed meanings of unnamed tags\n",
          f"From {len(names)} games ({', '.join(names)}). Generated by `sim/tools/guess_tags.py`; "
          f"tags seen fewer than {min_n} times are left out. These are guesses from correlations: "
          f"check one in the raw log before relying on it.\n",
          "| tag | changes | guess |", "|---|---|---|"]
    for t, s in rows:
        md.append(f"| {t} | {s.n} | {guess(s)} |")
    md.append("\n## Evidence per tag\n")
    for t, s in rows:
        vals = top(Counter({str(k): v for k, v in s.values.items()}), 6)
        md += [f"### {t} ({s.n} changes)\n",
               f"- guess: {guess(s)}",
               f"- on: {top(s.cardtype)}; phase: {top(s.phase, 3)}; block: {top(s.block)}",
               f"- values: {vals}; non-0/1: {s.nontrivial}; set at creation: {pct(s.created, s.n)}",
               f"- equals named tag (non-0/1 values): {top(s.mirror, 4, s.nontrivial) or '-'}",
               f"- entity id: {pct(s.is_entity, s.nontrivial)}; relation: {top(s.ref, 3, s.nontrivial) or '-'}; "
               f"points at: {top(s.ref_type, 3) or '-'}",
               f"- changed right after: {top(s.prev, 3) or '-'}",
               f"- cards: {top(s.cards, 4) or '-'}\n"]
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(md))
    print(f"{len(rows)} tags -> {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
