"""Extract card data and art from the installed Hearthstone client.

Requires UnityPy (installed in the project's .venv):
    .venv/bin/python -m hsbg extract

Output (data/client/):
    meta.json       game version, Unity version, extraction time
    cards.json      card id -> name, text template, base stats, tier, races, class,
                    type, script-data defaults, golden/base links, art texture names
    textures.json   texture name -> bundle file (index for art export)
    art/<tex>.webp  card art, exported on demand for cards used in archived games
    ui/*.png        frame pieces used by the card renderer (gems)

Read-only with respect to the game: it only opens Data/OSX/*.unity3d files.
"""
from __future__ import annotations

import collections
import glob
import json
import plistlib
import re
import time
from pathlib import Path

GAME = Path("/Applications/Hearthstone")
DATA_OSX = GAME / "Data/OSX"
APP = GAME / "Hearthstone.app/Contents"

# Tag ids (GameTag enum) used from CARD_TAG.
T_HEALTH, T_ATK, T_COST = 45, 47, 48
T_CLASS, T_RACE, T_TYPE, T_RARITY = 199, 200, 202, 203
T_TECH_LEVEL = 1440
T_GOLDEN_DBF, T_BASE_DBF = 1429, 1471
T_NUM = {2: 1, 3: 2, 4: 3, 5: 4, 6: 5, 7: 6}  # TAG_SCRIPT_DATA_NUM_1..6 (tag ids 2..7)

CLASSES = {1: "deathknight", 2: "druid", 3: "hunter", 4: "mage", 5: "paladin", 6: "priest", 7: "rogue",
           8: "shaman", 9: "warlock", 10: "warrior", 12: "neutral", 14: "demonhunter"}
RACES = {11: "Undead", 14: "Murloc", 15: "Demon", 17: "Mech", 18: "Elemental", 20: "Beast", 21: "Totem",
         23: "Pirate", 24: "Dragon", 26: "All", 43: "Quilboar", 92: "Naga"}
TYPES = {3: "HERO", 4: "MINION", 5: "SPELL", 6: "ENCHANTMENT", 7: "WEAPON", 10: "HERO_POWER",
         42: "BATTLEGROUND_SPELL", 43: "BATTLEGROUND_QUEST_REWARD", 44: "BATTLEGROUND_TRINKET",
         45: "BATTLEGROUND_ANOMALY"}
UI_TEXTURES = ["Gem_Attack_D_Fake", "Gem_Health_D_Fake"]
# Keyword effects shown on board minions: output name -> (client texture, processing)
KEYWORD_FX = {
    "taunt": ("GenFX_ally_taunt_d", "taunt_mask"),         # stone shield behind the minion
    "taunt_gold": ("GenFX_ally_taunt_gold", "taunt_mask"),
    "reborn": ("RebornMinionGlow", None),                  # cracked white shell
    "divine_shield": ("DivineShield_Bubble2", None),       # golden bubble
    "windfury": ("GenFX_windCentered", "luma_alpha"),      # wind swirl
    "poisonous": ("Poisonous", None),
    "venomous": ("Venomous", None),
    "stealth": ("StealthDome_old", None),
}
FX_MASKS = {"taunt_mask": "GenFX_ally_taunt_glow"}
TEXTURE_BUNDLES = ["cardtexture_*-texture-*.unity3d", "initial_*-texture-*.unity3d",
                   "portpremium_*-texture-*.unity3d", "cardasset_*-content-*.unity3d",
                   "essential_*-texture-*.unity3d", "essential_*-content-*.unity3d"]


def game_version() -> str:
    try:
        return plistlib.loads((APP / "Info.plist").read_bytes()).get("CFBundleVersion", "?")
    except OSError:
        return "?"


def unity_version() -> str:
    blob = (APP / "Frameworks/UnityPlayer.dylib").read_bytes()
    m = re.search(rb"\b(20\d\d|6\d{3})\.\d+\.\d+[fp]\d+\b", blob)
    if not m:
        raise RuntimeError("could not find the Unity version in UnityPlayer.dylib")
    return m.group().decode()


def _unitypy():
    try:
        import UnityPy  # noqa: WPS433
    except ImportError as exc:
        raise SystemExit("UnityPy is not installed. Run:\n  python3 -m venv .venv && .venv/bin/pip install UnityPy\n"
                         "then: .venv/bin/python -m hsbg extract") from exc
    UnityPy.config.FALLBACK_UNITY_VERSION = unity_version()
    import logging
    import warnings
    warnings.filterwarnings("ignore")
    logging.getLogger("UnityPy").setLevel(logging.ERROR)
    return UnityPy


# ---------------------------------------------------------------------- #
# card database (dbf.unity3d)
# ---------------------------------------------------------------------- #
def extract_cards(UnityPy, hsjson: dict) -> dict:
    env = UnityPy.load(str(DATA_OSX / "dbf.unity3d"))
    cont = env.container
    cards = cont["Assets/Game/DBF-Asset/CARD.asset"].read_typetree()["Records"]
    tags: dict = collections.defaultdict(dict)
    for t in cont["Assets/Game/DBF-Asset/CARD_TAG.asset"].read_typetree()["Records"]:
        tags[t["m_cardId"]][t["m_tagId"]] = t["m_tagValue"]
    extra_races = {r["m_isRaceTagId"]: r["m_ID"] for r in
                   cont["Assets/Game/DBF-Asset/CARD_RACE.asset"].read_typetree()["Records"] if r["m_isRaceTagId"]}

    # learn unknown type/race values from HearthstoneJSON where it agrees on the card id
    types, races = dict(TYPES), dict(RACES)
    votes_t, votes_r = collections.defaultdict(collections.Counter), collections.defaultdict(collections.Counter)
    for c in cards:
        h = hsjson.get(c["m_noteMiniGuid"] or "")
        if not h:
            continue
        tg = tags[c["m_ID"]]
        if T_TYPE in tg and h.get("type"):
            votes_t[tg[T_TYPE]][h["type"]] += 1
        if T_RACE in tg and len(h.get("races", [])) == 1:
            votes_r[tg[T_RACE]][h["races"][0]] += 1
    for k, v in votes_t.items():
        types.setdefault(k, v.most_common(1)[0][0])
    for k, v in votes_r.items():
        races.setdefault(k, v.most_common(1)[0][0].title())

    by_dbf = {c["m_ID"]: c["m_noteMiniGuid"] for c in cards}
    out = {}
    for c in cards:
        cid = c["m_noteMiniGuid"]
        if not cid:
            continue
        tg = tags[c["m_ID"]]
        name = (c["m_name"]["m_locValues"] or [""])[0]
        text = (c["m_textInHand"]["m_locValues"] or [""])[0]
        d = {"dbf": c["m_ID"], "name": name}
        if text:
            d["tpl"] = text
        if c.get("m_cardTextBuilderType"):
            d["builder"] = c["m_cardTextBuilderType"]
        if T_TYPE in tg:
            d["type"] = types.get(tg[T_TYPE], str(tg[T_TYPE]))
        if T_ATK in tg or T_HEALTH in tg:
            d["atk"], d["hp"] = tg.get(T_ATK, 0), tg.get(T_HEALTH, 0)
        if tg.get(T_TECH_LEVEL):
            d["tier"] = tg[T_TECH_LEVEL]
        if tg.get(T_CLASS):
            d["cls"] = CLASSES.get(tg[T_CLASS], "neutral")
        rs = []
        if tg.get(T_RACE):
            rs.append(tg[T_RACE])
        rs += [rid for tag_id, rid in extra_races.items() if tg.get(tag_id) and rid not in rs]
        if rs:
            d["races"] = [races.get(r, str(r)) for r in rs]
        nums = [tg.get(tag) for tag in sorted(T_NUM)]
        while nums and nums[-1] is None:
            nums.pop()
        if nums:
            d["nums"] = [n or 0 for n in nums]
        if tg.get(T_GOLDEN_DBF) in by_dbf:
            d["golden_id"] = by_dbf[tg[T_GOLDEN_DBF]]
        if tg.get(T_BASE_DBF) in by_dbf:
            d["base_id"] = by_dbf[tg[T_BASE_DBF]]
            d["golden"] = True
        out[cid] = d
    return out


# ---------------------------------------------------------------------- #
# art: carddef -> texture name, texture name -> bundle
# ---------------------------------------------------------------------- #
def _tex_name(path: str) -> str:
    return path.split(":")[0].rsplit(".", 1)[0] if path else ""


def extract_art_map(UnityPy, log=print) -> dict:
    out = {}
    files = sorted(glob.glob(str(DATA_OSX / "carddef_*.unity3d")))
    for i, f in enumerate(files):
        env = UnityPy.load(f)
        gos = {o.path_id: o.peek_name() for o in env.objects if o.type.name == "GameObject"}
        for o in env.objects:
            if o.type.name != "MonoBehaviour":
                continue
            try:
                tt = o.read_typetree()
            except Exception:
                continue
            if "m_PortraitTexturePath" not in tt:
                continue
            cid = gos.get(tt.get("m_GameObject", {}).get("m_PathID"))
            art = _tex_name(tt["m_PortraitTexturePath"])
            if cid and art:
                out[cid] = {"art": art}
                g = _tex_name(tt.get("m_GoldenPortraitTexturePath", ""))
                if g:
                    out[cid]["art_g"] = g
        if i % 50 == 0:
            log(f"  card definitions: {i + 1}/{len(files)} bundles")
    return out


def extract_texture_index(UnityPy, log=print) -> dict:
    files = []
    for pat in TEXTURE_BUNDLES:
        files += sorted(glob.glob(str(DATA_OSX / pat)))
    index = {}
    for i, f in enumerate(files):
        try:
            env = UnityPy.load(f)
        except Exception:
            continue
        for o in env.objects:
            if o.type.name == "Texture2D":
                try:
                    index.setdefault(o.peek_name(), Path(f).name)
                except Exception:
                    pass
        if i % 100 == 0:
            log(f"  texture index: {i + 1}/{len(files)} bundles")
    return index


def export_textures(UnityPy, names: set[str], index: dict, out_dir: Path, fmt="webp", log=print) -> int:
    out_dir.mkdir(parents=True, exist_ok=True)
    todo = {n for n in names if n and n in index and not (out_dir / f"{n}.{fmt}").exists()}
    by_bundle = collections.defaultdict(set)
    for n in todo:
        by_bundle[index[n]].add(n)
    done = 0
    for bundle, wanted in by_bundle.items():
        env = UnityPy.load(str(DATA_OSX / bundle))
        for o in env.objects:
            if o.type.name != "Texture2D":
                continue
            try:
                n = o.peek_name()
            except Exception:
                continue
            if n in wanted:
                img = o.read().image
                if fmt == "webp":
                    img.save(out_dir / f"{n}.webp", "WEBP", quality=85, method=4)
                else:
                    img.save(out_dir / f"{n}.{fmt}")
                wanted.discard(n)
                done += 1
    missing = todo - {p.stem for p in out_dir.glob(f"*.{fmt}")}
    if missing:
        log(f"  {len(missing)} textures not found: {sorted(missing)[:5]}…")
    return done


# ---------------------------------------------------------------------- #
# entry points
# ---------------------------------------------------------------------- #
def extract_keywords(lang="enUS") -> dict:
    """Keyword glossary from the client's string table (Strings/<lang>/GLOBAL.txt):
    {KEY: {"name", "text"}}. Battlegrounds wording (GLOBAL_KEYWORD_BACON_X) replaces the
    constructed one (GLOBAL_KEYWORD_X) when both exist."""
    path = GAME / "Strings" / lang / "GLOBAL.txt"
    if not path.exists():
        return {}
    raw = {}
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        parts = line.split("\t")
        if len(parts) >= 2 and parts[0].startswith("GLOBAL_KEYWORD_"):
            raw[parts[0][len("GLOBAL_KEYWORD_"):]] = parts[1].replace("\\n", "\n")
    out: dict = {}
    for key, name in raw.items():
        if key.endswith("_TEXT") or key.endswith("_MERC") or "_REF" in key:
            continue
        bg = key.startswith("BACON_")
        base = key[len("BACON_"):] if bg else key
        text = raw.get(key + "_TEXT", "")
        if base in out and out[base]["bg"] and not bg:
            continue
        out[base] = {"name": name, "text": text, "bg": bg}
    return out


def ensure_extracted(data_dir: Path, force=False, log=print) -> dict:
    """(Re)build cards.json / textures.json when the game version changed."""
    UnityPy = _unitypy()
    out = data_dir / "client"
    out.mkdir(parents=True, exist_ok=True)
    meta_path = out / "meta.json"
    meta = json.loads(meta_path.read_text()) if meta_path.exists() else {}
    version = game_version()
    if not (out / "keywords.json").exists() or meta.get("game_version") != version or force:
        _write(out / "keywords.json", extract_keywords())  # cheap: plain text file
    if not force and meta.get("game_version") == version and (out / "cards.json").exists():
        return meta
    t = time.time()
    log(f"Extracting card data from Hearthstone {version} (Unity {unity_version()})…")
    hsjson_path = data_dir / "cards" / "cards.compact.json"
    hsjson = json.loads(hsjson_path.read_text()) if hsjson_path.exists() else {}
    cards = extract_cards(UnityPy, hsjson)
    log(f"  {len(cards)} cards")
    art = extract_art_map(UnityPy, log)
    for cid, a in art.items():
        if cid in cards:
            cards[cid].update(a)
    log(f"  {len(art)} card definitions with art")
    index = extract_texture_index(UnityPy, log)
    log(f"  {len(index)} textures indexed")
    _write(out / "cards.json", cards)
    _write(out / "textures.json", index)
    export_textures(UnityPy, set(UI_TEXTURES), index, out / "ui", fmt="png", log=log)
    export_keyword_fx(UnityPy, index, out / "ui", log=log)
    meta = {"game_version": version, "unity_version": unity_version(),
            "extracted": time.strftime("%Y-%m-%d %H:%M:%S"), "seconds": round(time.time() - t)}
    _write(meta_path, meta)
    # art of the previous version may have changed: drop it
    if (out / "art").exists():
        for p in (out / "art").glob("*.webp"):
            p.unlink()
    log(f"Done in {meta['seconds']}s.")
    return meta


def export_keyword_fx(UnityPy, index: dict, ui_dir: Path, log=print):
    """Export keyword effect textures, cutting out the ones that have no transparency."""
    from PIL import Image, ImageFilter
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        names = {t for t, _ in KEYWORD_FX.values()} | set(FX_MASKS.values())
        export_textures(UnityPy, names, index, tmp, fmt="png", log=log)
        masks = {}
        if (tmp / "GenFX_ally_taunt_glow.png").exists():
            glow = Image.open(tmp / "GenFX_ally_taunt_glow.png").convert("L")
            masks["taunt_mask"] = glow.point(
                lambda v: 255 if v > 60 else int(v * 255 / 60) if v > 25 else 0).filter(ImageFilter.GaussianBlur(1))
        for out_name, (tex, proc) in KEYWORD_FX.items():
            src = tmp / f"{tex}.png"
            if not src.exists():
                continue
            im = Image.open(src).convert("RGBA")
            if proc in masks:
                im.putalpha(masks[proc].resize(im.size))
            elif proc == "luma_alpha":
                im.putalpha(im.convert("L"))
            im.save(ui_dir / f"fx_{out_name}.png")


def export_art_for_games(data_dir: Path, log=print) -> int:
    """Export art for every card referenced by archived replays (incremental)."""
    UnityPy = _unitypy()
    out = data_dir / "client"
    cards = json.loads((out / "cards.json").read_text())
    index = json.loads((out / "textures.json").read_text())
    if not (out / "ui" / "fx_taunt.png").exists():  # older extracts lacked keyword effects
        export_keyword_fx(UnityPy, index, out / "ui", log=log)
    wanted: set[str] = set()
    for rp in (data_dir / "games").glob("*/replay.json"):
        for cid in json.loads(rp.read_text()).get("cards", {}):
            c = cards.get(cid, {})
            base = cards.get(c.get("base_id", ""), {})
            wanted.update(x for x in (c.get("art"), c.get("art_g"), base.get("art")) if x)
    n = export_textures(UnityPy, wanted, index, out / "art", log=log)
    log(f"Exported {n} new card images ({len(wanted)} referenced).")
    return n


def _write(path: Path, obj):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(obj, ensure_ascii=False, separators=(",", ":")))
    tmp.replace(path)
