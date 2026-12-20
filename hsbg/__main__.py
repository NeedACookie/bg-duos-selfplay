"""hsbg — archive Hearthstone Battlegrounds games from Power.log for LLM analysis.

    python3 -m hsbg enable-logs     # write/merge Hearthstone log.config (restart HS after)
    python3 -m hsbg import          # archive new BG games from Hearthstone's Logs folder
    python3 -m hsbg watch           # keep importing every N seconds while you play
    python3 -m hsbg reprocess       # rebuild game.json/summary.md from archived raw logs
    python3 -m hsbg install-agent   # macOS: auto-import every 10 min via launchd
    python3 -m hsbg link-logs       # move Hearthstone's Logs folder to this drive (symlink)
    python3 -m hsbg serve           # open the web replayer (http://127.0.0.1:8765/web/)
    .venv/bin/python -m hsbg extract  # card data + art from the installed game client
"""
from __future__ import annotations

import argparse
import os
import plistlib
import subprocess
import sys
import time
from pathlib import Path

from .archive import import_logs, reprocess_all
from .cards import CardDB

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
HS_LOGS = Path("/Applications/Hearthstone/Logs")
LOGS_TARGET = ROOT / "hs_logs"  # where link-logs moves Hearthstone's Logs folder
LOG_CONFIG = Path.home() / "Library/Preferences/Blizzard/Hearthstone/log.config"
# Hearthstone truncates each log at 10 MB by default (a BG game's Power.log is larger).
CLIENT_CONFIG = Path("/Applications/Hearthstone/client.config")
CLIENT_SETTINGS = {"Log": {"FileSizeLimit.Int": "500000"}}  # KB
AGENT_LABEL = "local.hsreplays.import"
AGENT_PLIST = Path.home() / f"Library/LaunchAgents/{AGENT_LABEL}.plist"

SECTIONS = {
    "Power": {"LogLevel": "1", "FilePrinting": "true", "ConsolePrinting": "false", "ScreenPrinting": "false", "Verbose": "true"},
    "LoadingScreen": {"LogLevel": "1", "FilePrinting": "true", "ConsolePrinting": "false", "ScreenPrinting": "false", "Verbose": "false"},
}


def enable_logs() -> bool:
    a = merge_ini(LOG_CONFIG, SECTIONS)
    b = merge_ini(CLIENT_CONFIG, CLIENT_SETTINGS)
    return a or b


def merge_ini(path: Path, wanted_sections: dict) -> bool:
    """Ensure the needed sections exist, preserving any other sections (e.g. from trackers)."""
    sections: dict[str, dict[str, str]] = {}
    order: list[str] = []
    if path.exists():
        cur = None
        for line in path.read_text().splitlines():
            line = line.strip()
            if line.startswith("[") and line.endswith("]"):
                cur = line[1:-1]
                sections.setdefault(cur, {})
                order.append(cur)
            elif "=" in line and cur:
                k, v = line.split("=", 1)
                sections[cur][k.strip()] = v.strip()
    changed = False
    for name, wanted in wanted_sections.items():
        sec = sections.setdefault(name, {})
        if name not in order:
            order.append(name)
        for k, v in wanted.items():
            if sec.get(k, "").lower() != v:
                sec[k] = v
                changed = True
    if changed:
        path.parent.mkdir(parents=True, exist_ok=True)
        text = "\n\n".join(f"[{n}]\n" + "\n".join(f"{k}={v}" for k, v in sections[n].items()) for n in order)
        path.write_text(text + "\n")
    return changed


def client_sync(data_dir: Path, quiet=False):
    """Run the client extractor in the project venv (it has UnityPy): refreshes card data
    after a game patch and exports art for archived games. No-op if the venv is missing."""
    venv_py = ROOT / ".venv/bin/python"
    if not venv_py.exists():
        return
    r = subprocess.run([str(venv_py), "-m", "hsbg", "--data-dir", str(data_dir), "extract"],
                       cwd=ROOT, capture_output=True, text=True)
    if r.returncode != 0:
        print("warning: client extraction failed:\n" + (r.stderr or r.stdout)[-800:])
    elif not quiet:
        out = [l for l in r.stdout.splitlines() if l.strip() and "bundles" not in l]
        if out:
            print("\n".join(out))


def install_agent(interval: int):
    AGENT_PLIST.parent.mkdir(parents=True, exist_ok=True)
    plist = {
        "Label": AGENT_LABEL,
        "ProgramArguments": [sys.executable, "-m", "hsbg", "import", "--quiet"],
        "WorkingDirectory": str(ROOT),
        "StartInterval": interval,
        "RunAtLoad": True,
        "StandardOutPath": str(DATA / "agent.log"),
        "StandardErrorPath": str(DATA / "agent.log"),
    }
    DATA.mkdir(exist_ok=True)
    AGENT_PLIST.write_bytes(plistlib.dumps(plist))
    subprocess.run(["launchctl", "unload", str(AGENT_PLIST)], capture_output=True)
    subprocess.run(["launchctl", "load", str(AGENT_PLIST)], check=True)
    print(f"Installed {AGENT_PLIST} (runs every {interval}s).")


def serve(port: int, open_browser: bool):
    import functools
    import webbrowser
    from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

    class Handler(SimpleHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def end_headers(self):
            self.send_header("Cache-Control", "no-cache")
            super().end_headers()

    class Server(ThreadingHTTPServer):
        # the page opens ~50 requests at once (replay + asset probes); the default
        # listen backlog of 5 makes the OS refuse some of them
        request_queue_size = 128
        daemon_threads = True

    httpd = Server(("127.0.0.1", port), functools.partial(Handler, directory=str(ROOT)))
    url = f"http://127.0.0.1:{port}/web/"
    print(f"Replayer at {url}  (Ctrl-C to stop)")
    if open_browser:
        webbrowser.open(url)
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass


def hs_running() -> bool:
    r = subprocess.run(["pgrep", "-f", "Hearthstone.app/Contents/MacOS"], capture_output=True)
    return r.returncode == 0


def link_logs(target: Path, src: Path = HS_LOGS) -> None:
    """Move Hearthstone's Logs folder to `target` and leave a symlink in its place.

    Hearthstone has no setting for the log location, so a symlink is the only option.
    Safe to re-run (e.g. after a game update recreated a real Logs folder)."""
    import shutil
    target = target.resolve()
    if src.is_symlink():
        cur = Path(os.readlink(src))
        if cur == target:
            print(f"Already linked: {src} -> {target}" + ("" if target.is_dir() else "  (target missing: is the drive connected?)"))
            target.mkdir(parents=True, exist_ok=True)
            return
        sys.exit(f"{src} already links to {cur}; remove that link first if you want {target}.")
    if hs_running():
        sys.exit("Hearthstone is running; quit it first (it keeps its log files open).")
    target.mkdir(parents=True, exist_ok=True)
    if src.is_dir():
        for item in src.iterdir():
            dest = target / item.name
            if item.is_dir():
                shutil.copytree(item, dest, dirs_exist_ok=True)
            else:
                shutil.copy2(item, dest)
            # verify before deleting anything
            files = [f for f in item.rglob("*") if f.is_file()] if item.is_dir() else [item]
            for f in files:
                d = dest / f.relative_to(item) if item.is_dir() else dest
                if not d.is_file() or d.stat().st_size != f.stat().st_size:
                    sys.exit(f"Copy check failed for {f}; original left untouched.")
            print(f"  copied {item.name}")
        shutil.rmtree(src)
    elif src.exists():
        sys.exit(f"{src} is not a folder; not touching it.")
    src.symlink_to(target, target_is_directory=True)
    print(f"Linked {src} -> {target}")


def check_logs_link(logs_dir: Path) -> None:
    if logs_dir != HS_LOGS:
        return
    if logs_dir.is_symlink() and not logs_dir.exists():
        print(f"WARNING: {logs_dir} points to {os.readlink(logs_dir)}, which is missing. Connect the drive "
              "before starting Hearthstone, or that session is not logged.")
    elif LOGS_TARGET.is_dir() and not logs_dir.is_symlink():
        print(f"WARNING: {logs_dir} is a real folder again (game update/repair?). Quit Hearthstone and run "
              "`python3 -m hsbg link-logs` to move it back to the external drive.")


def main(argv=None):
    ap = argparse.ArgumentParser(prog="hsbg", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--logs-dir", type=Path, default=HS_LOGS)
    ap.add_argument("--data-dir", type=Path, default=DATA)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("enable-logs")
    imp = sub.add_parser("import")
    imp.add_argument("--quiet", action="store_true")
    w = sub.add_parser("watch")
    w.add_argument("--interval", type=int, default=60)
    sub.add_parser("reprocess")
    c = sub.add_parser("cards")
    c.add_argument("--refresh", action="store_true")
    ia = sub.add_parser("install-agent")
    ia.add_argument("--interval", type=int, default=600)
    sub.add_parser("uninstall-agent")
    ll = sub.add_parser("link-logs", help="move Hearthstone's Logs folder to the external drive via a symlink")
    ll.add_argument("--target", type=Path, default=LOGS_TARGET)
    ex = sub.add_parser("extract")
    ex.add_argument("--force", action="store_true", help="re-extract even if the game version is unchanged")
    sv = sub.add_parser("serve")
    sv.add_argument("--port", type=int, default=8765)
    sv.add_argument("--no-browser", action="store_true")
    a = ap.parse_args(argv)

    if a.cmd == "enable-logs":
        changed = enable_logs()
        print(f"{'Updated' if changed else 'Already OK'}: {LOG_CONFIG}, {CLIENT_CONFIG}")
        if changed:
            print("Restart Hearthstone for logging changes to take effect.")
        return
    if a.cmd == "uninstall-agent":
        subprocess.run(["launchctl", "unload", str(AGENT_PLIST)], capture_output=True)
        AGENT_PLIST.unlink(missing_ok=True)
        print("Removed launch agent.")
        return
    if a.cmd == "link-logs":
        link_logs(a.target)
        return
    if a.cmd == "extract":
        from .client import ensure_extracted, export_art_for_games
        ensure_extracted(a.data_dir, force=a.force)
        export_art_for_games(a.data_dir)
        return
    if a.cmd == "serve":
        serve(a.port, not a.no_browser)
        return
    if a.cmd == "install-agent":
        install_agent(a.interval)
        return

    db = CardDB(a.data_dir / "cards", refresh=getattr(a, "refresh", False))
    if a.cmd == "cards":
        print(f"{len(db.by_id)} cards cached in {db.path}")
    elif a.cmd == "import":
        if enable_logs() and not a.quiet:
            print(f"Note: logging was not fully enabled; fixed {LOG_CONFIG}. Restart Hearthstone.")
        check_logs_link(a.logs_dir)
        client_sync(a.data_dir, a.quiet)
        db = CardDB(a.data_dir / "cards")  # reload: client data may have been refreshed
        n = import_logs(a.logs_dir, a.data_dir, db, verbose=not a.quiet)
        if n:
            client_sync(a.data_dir, a.quiet)
        if not a.quiet or n:
            print(f"{time.strftime('%Y-%m-%d %H:%M:%S')} imported {n} game(s) → {a.data_dir / 'index.md'}")
    elif a.cmd == "watch":
        print(f"Watching {a.logs_dir} every {a.interval}s (Ctrl-C to stop)")
        while True:
            n = import_logs(a.logs_dir, a.data_dir, db, verbose=True)
            if n:
                client_sync(a.data_dir)
                print(f"{time.strftime('%H:%M:%S')} imported {n} game(s)")
            time.sleep(a.interval)
    elif a.cmd == "reprocess":
        client_sync(a.data_dir)
        db = CardDB(a.data_dir / "cards")
        print(f"Reprocessed {reprocess_all(a.data_dir, db)} game(s)")
        client_sync(a.data_dir)


if __name__ == "__main__":
    os.chdir(ROOT)
    main()
