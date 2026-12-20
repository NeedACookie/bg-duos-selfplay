"""Find Power.logs, split them into Battlegrounds games, and archive each game as
raw log + structured JSON + Markdown summary. Idempotent: re-running only
(re)writes games whose raw log changed."""
from __future__ import annotations

import gzip
import hashlib
import json
import re
import shutil
import time
from datetime import datetime, timedelta
from pathlib import Path

from .cards import CardDB
from .powerlog import split_games
from .render import render
from .replay import ReplayBuilder

IN_PROGRESS_GRACE = 15 * 60  # seconds: incomplete games in a fresh log are probably still being played


def find_power_logs(logs_dir: Path) -> list[Path]:
    found = [p for p in logs_dir.glob("*/*") if p.name.lower() == "power.log"]
    found += [p for p in logs_dir.glob("*") if p.is_file() and p.name.lower() == "power.log"]
    return sorted(found)


def game_type_of(lines: list[str]) -> str:
    # a reconnect starts with a full state dump (~6k lines) before GameType is printed
    for line in lines:
        if "GameState.DebugPrintGame() - GameType=" in line:
            return line.rsplit("GameType=", 1)[1].strip()
    return ""


def process_game(lines, game_id, start, end, source, out_dir: Path, db: CardDB, raw_sha=None,
                 segments: list[dict] | None = None) -> dict:
    """`segments`: for a game split by reconnects, [{start, end, lines}] in order; `lines`
    is then the concatenation of all segments."""
    if segments and len(segments) > 1:
        return _process_merged(lines, game_id, source, out_dir, db, raw_sha, segments)
    rb = ReplayBuilder(db)
    data = rb.run(lines)
    data = {
        "game_id": game_id,
        "start": start.isoformat() if start else None,
        "end": end.isoformat() if end else None,
        "duration_min": round((end - start).total_seconds() / 60, 1) if start and end else None,
        "source_log": str(source),
        "raw_sha1": raw_sha,
        **data,
    }
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "game.json").write_text(json.dumps(data, indent=1, ensure_ascii=False))
    (out_dir / "summary.md").write_text(render(data, game_id))
    rp = rb.replay({
        "game_id": game_id, "start": data["start"], "player": data["player"],
        "hero": data["hero"], "placement": data["placement"], "complete": data["complete"],
        "anomaly": data["anomaly"],
    })
    (out_dir / "replay.json").write_text(json.dumps(rp, ensure_ascii=False, separators=(",", ":")))
    return data


def _merge_rounds(datas: list[dict]) -> list[dict]:
    by: dict[int, dict] = {}
    for d in datas:
        for r in d.get("rounds", []):
            n = r["round"]
            if n not in by:
                by[n] = dict(r)
                continue
            old = by[n]
            merged = dict(old)
            merged.update({k: v for k, v in r.items() if v not in (None, [], {})})
            # shop actions before the disconnect + after the reconnect
            merged["actions"] = (old.get("actions") or []) + (r.get("actions") or [])
            by[n] = merged
    return [by[k] for k in sorted(by)]


def _process_merged(lines, game_id, source, out_dir, db, raw_sha, segments):
    datas, replays, builders = [], [], []
    pos = 0
    for seg in segments:
        part = lines[pos:pos + seg["lines"]]
        pos += seg["lines"]
        rb = ReplayBuilder(db)
        datas.append(rb.run(part))
        builders.append(rb)
    first, last = datas[0], datas[-1]
    start = datetime.fromisoformat(segments[0]["start"])
    end = datetime.fromisoformat(segments[-1]["end"]) if segments[-1].get("end") else None
    data = dict(last)
    for k in ("hero_choice", "player"):
        if first.get(k):
            data[k] = first[k]
    data["rounds"] = _merge_rounds(datas)
    data["rounds_played"] = max((r["round"] for r in data["rounds"]), default=0)
    data["choices"] = [c for d in datas for c in d.get("choices", [])]
    data["tribes_seen_in_shop"] = sorted({t for d in datas for t in (d.get("tribes_seen_in_shop") or [])})
    sm = {}
    for d in datas:
        sm.update(d.get("stat_mismatches") or {})
    data["stat_mismatches"] = sm
    ref = {}
    for d in datas:
        cr = d.get("card_reference")
        if isinstance(cr, dict):
            ref.update(cr)
    if ref:
        data["card_reference"] = ref
    data["parser_warnings"] = [w for d in datas for w in d.get("parser_warnings", [])] + [
        f"merged {len(segments)} log segments (client reconnected)"]
    data = {
        "game_id": game_id,
        "start": start.isoformat(),
        "end": end.isoformat() if end else None,
        "duration_min": round((end - start).total_seconds() / 60, 1) if end else None,
        "source_log": str(source),
        "raw_sha1": raw_sha,
        "segments": segments,
        **{k: v for k, v in data.items() if k not in ("game_id", "start", "end")},
    }
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "game.json").write_text(json.dumps(data, indent=1, ensure_ascii=False))
    (out_dir / "summary.md").write_text(render(data, game_id))
    meta = {"game_id": game_id, "start": data["start"], "player": data["player"], "hero": data["hero"],
            "placement": data["placement"], "complete": data["complete"], "anomaly": data["anomaly"]}
    rps = [rb.replay(meta) for rb in builders]
    rp = dict(rps[-1])
    rp["cards"] = {k: v for r in rps for k, v in r.get("cards", {}).items()}
    rp["frames"] = [f for r in rps for f in r.get("frames", [])]
    rp.update(meta)
    (out_dir / "replay.json").write_text(json.dumps(rp, ensure_ascii=False, separators=(",", ":")))
    return data


GOTO_RE = re.compile(r"^\w (\d+):(\d+):(\d+).*GotoGameServe\(\) - .*?game=(\d+), client=(\d+).*reconnecting=(\w+)")


def server_connections(session_dir: Path) -> list[tuple[datetime, str, bool]]:
    """(time, server game key, reconnecting) from the client's network log lines."""
    m = re.search(r"(\d{4})_(\d{2})_(\d{2})_(\d{2})_(\d{2})_(\d{2})", session_dir.name)
    if not m:
        return []
    base = datetime(*map(int, m.groups()))
    out, seen = [], set()
    for name in ("Hearthstone.log", "GameNetLogger.log"):
        f = session_dir / name
        if not f.exists():
            continue
        with f.open("r", encoding="utf-8", errors="replace") as fh:
            for line in fh:
                g = GOTO_RE.match(line)
                if not g:
                    continue
                t = base.replace(hour=int(g[1]), minute=int(g[2]), second=int(g[3]), microsecond=0)
                if t < base - timedelta(minutes=1):
                    t += timedelta(days=1)
                item = (t, f"{g[4]}/{g[5]}", g[6] == "True")
                if item not in seen:
                    seen.add(item)
                    out.append(item)
    return sorted(out)


def log_was_truncated(log: Path) -> bool:
    """Hearthstone writes this banner, then stops logging until restarted."""
    with open(log, "rb") as fh:
        fh.seek(max(0, log.stat().st_size - 4096))
        return b"Truncating log, which has reached the size limit" in fh.read()


def import_logs(logs_dir: Path, data_dir: Path, db: CardDB, verbose=True) -> int:
    games_dir = data_dir / "games"
    new = 0
    segs = []  # (RawGame, fresh, is_last_in_log, conn)
    for log in find_power_logs(logs_dir):
        fresh = time.time() - log.stat().st_mtime < IN_PROGRESS_GRACE
        if verbose and log_was_truncated(log):
            print(f"  WARNING: {log.parent.name}: Hearthstone hit its log size limit and stopped "
                  "logging for the rest of that session; later games are lost. "
                  "Run `python3 -m hsbg enable-logs` and fully restart Hearthstone.")
        conns = server_connections(log.parent)
        games = split_games(log)
        for i, g in enumerate(games):
            if "BATTLEGROUNDS" not in game_type_of(g.lines):
                continue
            before = [c for c in conns if g.start and c[0] <= g.start + timedelta(seconds=5)]
            conn = before[-1] if before and g.start - before[-1][0] < timedelta(minutes=10) else None
            segs.append((g, fresh, i == len(games) - 1, conn))

    # join reconnect segments of the same server game
    groups: list[list] = []
    for item in sorted(segs, key=lambda x: x[0].start):
        g, _, _, conn = item
        if conn and conn[2]:
            prev = next((gr for gr in reversed(groups) if gr[0][3] and gr[0][3][1] == conn[1]
                         and g.start - gr[-1][0].end < timedelta(hours=1)), None)
            if prev is not None:
                prev.append(item)
                continue
        groups.append([item])

    for group in groups:
        first, last = group[0][0], group[-1][0]
        game_id = first.start.strftime("%Y-%m-%d_%H-%M-%S")
        lines = [l for item in group for l in item[0].lines]
        raw = "".join(lines).encode()
        sha = hashlib.sha1(raw).hexdigest()
        out = games_dir / game_id
        # earlier imports may have saved later segments as separate games
        for item in group[1:]:
            stale = games_dir / item[0].start.strftime("%Y-%m-%d_%H-%M-%S")
            if stale != out and (stale / "game.json").exists():
                shutil.rmtree(stale)
                if verbose:
                    print(f"  {stale.name}: merged into {game_id} (reconnect)")
        meta = out / "game.json"
        if meta.exists():
            try:
                if json.loads(meta.read_text()).get("raw_sha1") == sha:
                    continue
            except json.JSONDecodeError:
                pass
        complete = any("tag=STATE value=COMPLETE" in l and "GameState." in l for l in last.lines[-3000:])
        _, fresh, is_last, _ = group[-1]
        if not complete and fresh and is_last:
            if verbose:
                print(f"  {game_id}: in progress, skipping for now")
            continue
        segments = [{"start": it[0].start.isoformat(), "end": it[0].end.isoformat() if it[0].end else None,
                     "lines": len(it[0].lines), "log": str(it[0].source)} for it in group]
        out.mkdir(parents=True, exist_ok=True)
        with gzip.open(out / "power.log.gz", "wb") as fh:
            fh.write(raw)
        data = process_game(lines, game_id, first.start, last.end, first.source, out, db, sha,
                            segments if len(group) > 1 else None)
        new += 1
        if verbose:
            h = (data.get("hero") or {}).get("name", "?")
            extra = f", merged {len(group)} segments" if len(group) > 1 else ""
            print(f"  saved {game_id}: {h}, place {data.get('placement')}, "
                  f"{data.get('rounds_played')} rounds{'' if data['complete'] else ' (incomplete)'}{extra}")
    write_index(data_dir)
    return new


def reprocess_all(data_dir: Path, db: CardDB) -> int:
    n = 0
    for gz in sorted((data_dir / "games").glob("*/power.log.gz")):
        out = gz.parent
        old = {}
        if (out / "game.json").exists():
            old = json.loads((out / "game.json").read_text())
        with gzip.open(gz, "rt", encoding="utf-8", errors="replace") as fh:
            lines = fh.readlines()
        start = datetime.fromisoformat(old["start"]) if old.get("start") else datetime.strptime(out.name, "%Y-%m-%d_%H-%M-%S")
        end = datetime.fromisoformat(old["end"]) if old.get("end") else None
        process_game(lines, out.name, start, end, old.get("source_log", ""), out, db, old.get("raw_sha1"),
                     old.get("segments"))
        n += 1
    write_index(data_dir)
    return n


def write_index(data_dir: Path):
    rows = []
    for meta in sorted((data_dir / "games").glob("*/game.json")):
        try:
            g = json.loads(meta.read_text())
        except json.JSONDecodeError:
            continue
        last = g["rounds"][-1] if g.get("rounds") else {}
        rows.append({
            "game_id": g["game_id"],
            "hero": (g.get("hero") or {}).get("name"),
            "placement": g.get("placement"),
            "rounds": g.get("rounds_played"),
            "final_tier": (last.get("end_of_turn") or {}).get("tier"),
            "anomaly": g.get("anomaly"),
            "tribes": g.get("tribes_seen_in_shop"),
            "final_board": [c["name"] for c in g.get("final_board", [])],
            "complete": g.get("complete"),
            "duration_min": g.get("duration_min"),
            "path": f"games/{g['game_id']}/summary.md",
        })
    with (data_dir / "index.jsonl").open("w") as fh:
        for r in rows:
            fh.write(json.dumps(r, ensure_ascii=False) + "\n")

    done = [r for r in rows if r["complete"] and r["placement"]]
    md = ["# Battlegrounds game index", ""]
    if done:
        avg = sum(r["placement"] for r in done) / len(done)
        top4 = sum(r["placement"] <= 4 for r in done) / len(done)
        wins = sum(r["placement"] == 1 for r in done)
        md.append(f"{len(done)} complete games · avg place {avg:.2f} · top-4 {top4:.0%} · 1st place {wins}")
        md.append("")
    md.append("| Game | Hero | Place | Rounds | Final tier | Anomaly | Final board |")
    md.append("|---|---|---|---|---|---|---|")
    for r in reversed(rows):
        md.append(
            f"| [{r['game_id']}]({r['path']}) | {r['hero'] or '?'} | {r['placement'] or '?'}"
            f"{'' if r['complete'] else ' (incomplete)'} | {r['rounds']} | {r['final_tier'] or '?'} | "
            f"{r['anomaly'] or ''} | {', '.join(r['final_board'])} |"
        )
    (data_dir / "index.md").write_text("\n".join(md) + "\n")
