"""Export HearthSim's GameTag names (python-hearthstone, MIT) to hsbg/tag_names.json.

The client logs some tags by number only (e.g. `tag=3081`). The parser uses this table
to turn the ones HearthSim knows into names (3081 -> IS_BACON_POOL_SPELL); unknown
numbers stay numeric. Re-run after `pip install -U hearthstone`:

    .venv/bin/python sim/tools/export_tag_names.py
"""
import json
from importlib.metadata import version
from pathlib import Path

from hearthstone.enums import GameTag

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "hsbg" / "tag_names.json"


def main():
    names = {str(t.value): t.name for t in GameTag}
    OUT.write_text(json.dumps({"source": f"python-hearthstone {version('hearthstone')} (MIT)",
                               "names": names}, indent=0, sort_keys=True))
    print(f"{len(names)} tag names -> {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
