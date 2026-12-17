"""Generate the oras-modkit mappings: data/mappings.json, docs/ (GitHub Pages) and
include/oras_mappings.h, for Pokemon Alpha Sapphire / Omega Ruby v1.4.

    python -I tools/generate.py --atlas <eonRS-git>/config/as-v1.4/knowledge --decomp <oras-decomp>
                                [--include-bulk] [--counts]

Sources (read only; nothing of the game is read, only names, addresses and sizes):
  - the Atlas records (eonRS-git config/as-v1.4/knowledge/records.json and records/*.json):
    entries with status STATIC_VERIFIED or RUNTIME_VERIFIED. The bulk records
    (auto_clones, auto_thunks: unnamed machine-code clones and branch thunks) are left
    out unless --include-bulk is given.
  - oras-decomp: config/as-v1.4/matched.csv (matched functions), symbols.txt,
    functions.csv (sizes), config/or-v1.4/map.csv + functions.csv (Omega Ruby addresses),
    ctors.csv / vtables.csv (vtables), include/**/Unk_*.h (struct layouts) and the
    comment above each matched function in src/ (its description).

Confidence:
  matched   the function compiles from oras-decomp's source to the game's bytes; a field
            offset or vtable used by such a function.
  verified  an Atlas entry with STATIC_VERIFIED or RUNTIME_VERIFIED status.
  guessed   a layout or vtable in oras-decomp's headers that no matched function proves yet.
Confidence is about the address/offset and size. Names are mostly placeholders
(f_, sub_, Unk_) or candidates; the description says so.
"""
import argparse
import csv
import html
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONF_RANK = {"matched": 0, "verified": 1, "guessed": 2}

TOPICS = [
    ("battle", "Battle", "Battle engine, battle UI and battle facilities."),
    ("field", "Field", "Overworld: map, player, field events, camera, areas."),
    ("party", "Pokémon data", "Party list, boxes, summary, Pokédex, Pokémon objects and their data."),
    ("items", "Items", "Bag, berries, Pokéblock case."),
    ("save", "Save data", "Saving, battle video and photo saving."),
    ("text", "Text", "Message windows, text and number input, language."),
    ("ui", "UI", "Menus, title, input devices, rendering and sub-screen UI."),
    ("other", "Other", "Everything not yet placed in a topic: system, contests, trading, GTS, test modules."),
]
TOPIC_IDS = [t[0] for t in TOPICS]

MODULE_TOPIC = [
    (r"^Dll(Battle|Sparring|Colosseum|VSDemo|LiveCup|TrialHouse)", "battle"),
    (r"^Dll(Field|US|SkyTrip|Townmap|BackGround|SecretBase)", "field"),
    (r"^Dll(PokeList|Status|Box|PokeViewer|WazaOboe|WazaOmoidashi|ShinkaDemo|EggDemo|Kawaigari|Poke3Select|SangoZukan|ZkUtil|DebugPokeMake)", "party"),
    (r"^Dll(Bag|Nuts|PorocCase)", "items"),
    (r"^Dll(GameClearSave|PhotoSaver|Report)", "save"),
    (r"^Dll(StrInput|NumberInput|PssMessageWindow|DialogCommon|LangSelect)", "text"),
    (r"^Dll(StartMenu|Config|PCMenu|Title|Pss|Heading|SubScreenTutorial|TrainerCase|Commendation|PhotoViewer)", "ui"),
]
RECORD_FILE_TOPIC = {"battle": "battle", "overworld": "field", "pokemon": "party", "ui": "ui", "renderer": "ui"}
KEYWORDS = [
    (r"(save|backup)", "save"),
    (r"(message|text|string|font|glyph|utf-?16|wchar)", "text"),
    (r"(archive|heap|file|memory|\bcro\b|loadcro|thread|elapsed)", "other"),  # system services
    (r"(item|bag|berry|pokeblock|shop)", "items"),
    (r"(battle|damage|trainer|mega|hpgauge)", "battle"),
    (r"(party|pokemon|pokémon|species|shiny|cry|experience|maxhp|coredata)", "party"),
    (r"(field|overworld|zone|weather|map|camera|player|dexnav|region)", "field"),
    (r"(menu|button|key|controller|touch|circle ?pad|dpad|device|render|frustum|drawmodel|\bui\b)", "ui"),
]


def module_topic(module):
    for pattern, topic in MODULE_TOPIC:
        if re.search(pattern, module):
            return topic
    return None


def keyword_topic(text):
    text = re.sub(r"\bDll\w+", "", text or "")  # "Twin of DllField:0x..." says nothing of the topic
    for pattern, topic in KEYWORDS:
        if re.search(pattern, text, re.I):
            return topic
    return None


def one_line(text, limit=170):
    text = " ".join((text or "").split())
    # drop the Atlas's "Static verification of f_X (0x..., ...)" preamble
    text = re.sub(r"^Static (verification|disassembly)( of)? \S+( \([^)]*\))?( \([^)]*\))?( confirms| verifies)?[.:]?\s*", "", text)
    if text[:1].islower():
        text = text[0].upper() + text[1:]
    m =re.match(r"(.+?[.;])(\s|$)", text)
    if m:
        text = m.group(1).rstrip(";.") + "."
    if len(text) > limit:
        text = text[: limit - 1].rsplit(" ", 1)[0] + "…"
    return text


# --------------------------------------------------------------------------- modder view
# The topic pages show only functions a modder can use: ones with a real (candidate) name such
# as kIsShiny or kStartTrainerBattle. Placeholders (f_, sub_, Unk_), machine-code clones,
# thunks, tiny accessors, vtables and struct offsets go to the "Decomp internals" pages.

AREAS = [
    ("battle", "Battle", "Starting battles, battle music, trainer models, weather, the battle controller."),
    ("pokemon", "Pokémon", "Shininess, HP and experience, cries, the party list."),
    ("items", "Items & shops", "Shop stock and purchases, item lookup."),
    ("field", "Overworld", "Zones, weather, wild and static encounters, the player, camera, scripts."),
    ("text", "Text", "Text files, text tags, fonts, text boxes."),
    ("graphics", "Graphics", "Models, materials, lights, layouts and panes, particles, fades."),
    ("input", "Input", "Buttons, D-pad, circle pad, touch screen."),
    ("audio", "Audio", "Music, sound effects, cries."),
    ("system", "System", "Files and archives, CRO loading, heaps, time, random numbers, the main loop."),
]
AREA_IDS = [a[0] for a in AREAS]
AREA_RULES = [
    (r"Sound|Music|PlayCry", "audio"),
    (r"Touchscreen|CirclePad|Dpad|Keyboard(?!WordFilter)|DeviceGet|Controller(Get|Is)(Released|New|Key|Repeated)", "input"),
    (r"Shop|Item|Bag|Berry", "items"),
    (r"Battle|Trainer|Wild|Mega|HpGauge|^kController|Situation|Broadcaster|MoveListener|EntryAnimation|^kUpdateView", "battle"),
    (r"Shiny|Pokemon|MaxHp|Experience|Party|DataAccessor|CoreData|Motion", "pokemon"),
    (r"Zone|Weather|Encounter|Player|Camera|TownMap|Region|DexNav|Script|Overworld|Trade|MoveModel|ResidentModel|CreateModels", "field"),
    (r"Text|Font|Glyph|Lang|WordFilter|String", "text"),
    (r"H3d|Graphics|Scene|Light|Shader|Mesh|Layout|Pane|Particle|Model|Fade|Framebuffer|Scissor|Render|Animation|Image|Picture|scene_|Frustum|Resource|Effect", "graphics"),
    (r"Archive|File|Fs|Heap|Cro|Memory|Time|Random|Thread|Loop|Entrypoint|Process|CallApp|Backup|Frame|critical|nn_", "system"),
]
NOISE_NAME = re.compile(
    r"(\+0x|\bat \+|trampoline|thunk|stub|veneer|epilogue|prologue|indirect|guest|register|\bword\b|\bbyte\b|"
    r"pointer|literal|dispatch|tail|clone|twin|return without|\bslot\b|flag at|field at|\br\d+\b|return_const|"
    r"offset|load_u\d|write_u\d|store_u\d|increment_|decrement_|module words|^clear |copy_fields|state-machine|"
    r"\(m0\w+_f_|^function\.|wrapper|forward|placeholder|no-op|noop|\bnop\b|unknown|vtable|ctor|dtor|"
    r"constructor|destructor|operator|crt_|Indexed|Entry|[0-9A-F]{5,}|^Dll\w+_|state\d|context)", re.I)
GAME_WORD = re.compile(r"(shop|bag|pokemon|pokémon|battle|lang|save|item|trainer|encounter|zone|weather|"
                       r"contest|berry|pocket|party|text|frustum)", re.I)
NOISE_NOTE = re.compile(r"(guest|\br\d+\b|\bsp\b|\+0x|0x[0-9A-F]{4,}|x86|disassembl|lift|literal|stack|basic block|"
                        r"\bleaf\b|span|host code|\bf_[0-9A-F]|\bsub_|recompil|wrapper|register|\blr\b|\bpc\b|\bbl\b|"
                        r"push|pop|branch|instruction|opcode|code\d+\.o|lines|non-truncated|struct at|byte at|word at|\[|m0\d\d_|"
                        r"pointer|implements|^As |dereference|routine|helper|lookup of)",
                        re.I)


def modder_area(e):
    """The area of a function a modder can use, or None for decomp internals."""
    if e["kind"] != "function" or e.get("as_addr") is None:
        return None
    n = e["name"]
    if re.fullmatch(r"(system::)?k[A-Z]\w+", n):
        pass
    elif re.match(r"^(f_|sub_|m\d+_f_|t_|_Z|Unk_|FUN_|j_)", n) or NOISE_NAME.search(n) or not GAME_WORD.search(n):
        return None
    elif (e.get("size") or 0) <= 16:
        return None
    key = n.split("::")[-1]
    if e["module"] == "DllBattle":
        return "battle"
    for pattern, area in AREA_RULES:
        if re.search(pattern, key):
            return area
    if e["module"] == "DllField":
        return "field"
    return "system"


def humanize(name):
    """kStartTrainerBattle -> 'Start trainer battle'."""
    n = name.split("::")[-1]
    if re.fullmatch(r"k[A-Z]\w+", n):
        n = n[1:]
    if " " in n:
        return n[0].upper() + n[1:]
    n = n.replace("_", " ")
    n = re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", " ", n)
    words = n.split()
    keep = {"HP", "UV", "RGB", "CRO", "SD", "GTS", "H3d"}
    out = [w if w in keep or (len(w) > 1 and w.isupper()) else w.lower() for w in words]
    for i, w in enumerate(out):
        out[i] = {"hp": "HP", "h3d": "H3D", "rgb": "RGB", "uv": "UV", "cro": "CRO", "sdmc": "SD card", "dex": "Dex",
                  "nav": "Nav", "fs": "file system", "mega": "Mega"}.get(w, w)
    s = " ".join(out)
    s = s.replace("Dex Nav", "DexNav").replace("dex nav", "DexNav")
    return s[0].upper() + s[1:] if s else name


def clean_note(desc):
    """A short plain note from the Atlas/decomp description, or '' when it only speaks of machine code."""
    d = one_line(desc or "", 140)
    if not d or NOISE_NOTE.search(d) or re.match(r"^(Twin|Clone|Thunk|Static|Statically|Verified|Matched)", d):
        return ""
    return d


def hx(n, width=8):
    return None if n is None else f"0x{n:0{width}X}"


def module_name(m):
    return "code.bin" if m in ("main", "code.bin") else m


# --------------------------------------------------------------------------- inputs

def read_functions(path):
    """(module, start) -> body size."""
    sizes = {}
    with open(path, newline="") as f:
        for row in csv.DictReader(f):
            if row["body"]:
                sizes[(row["module"], int(row["start"], 16))] = int(row["body"])
    return sizes


def read_or_map(path):
    out = {}
    with open(path, newline="") as f:
        for row in csv.DictReader(f):
            out[(row["module"], int(row["start"], 16))] = (int(row["other"], 16), row["status"])
    return out


def parse_where(where):
    if ":" not in where:
        return "code.bin", int(where, 16)
    module, addr = where.split(":")
    return module_name(module), int(addr, 16)


def matched_descriptions(decomp):
    """'<module>:0x<addr>' -> the // comment directly above the //! line of a matched source."""
    out = {}
    for path in (decomp / "src").rglob("*.cpp"):
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        for i, line in enumerate(lines):
            m = re.match(r"\s*//!\s+(\S+)", line)
            if not m:
                continue
            j, comment = i - 1, []
            while j >= 0 and re.match(r"\s*//(?!!)", lines[j]):
                comment.insert(0, re.sub(r"^\s*//\s?", "", lines[j]))
                j -= 1
            mod, addr = parse_where(m.group(1))
            if comment:
                out[(mod, addr)] = " ".join(comment)
    return out


# ------------------------------------------------------------------ struct layouts

PRIM = {"u8": 1, "s8": 1, "bool": 1, "char": 1, "u16": 2, "s16": 2, "u32": 4, "s32": 4,
        "f32": 4, "int": 4, "unsigned": 4}


def strip_comments(src):
    return re.sub(r"/\*.*?\*/", "", src, flags=re.S)


def parse_headers(include_dir):
    """Return structs: name -> dict(file, comment, base, members[(type, name, count)], virtual, methods)."""
    structs = {}
    for path in sorted(include_dir.rglob("Unk_*.h")):
        text = path.read_text(encoding="utf-8")
        lines = text.splitlines()
        i = 0
        while i < len(lines):
            m = re.match(r"\s*struct\s+(\w+)\s*(?::\s*(\w+))?\s*\{\s*$", lines[i])
            if not m or lines[i].rstrip().endswith("\\"):
                i += 1
                continue
            name, base = m.group(1), m.group(2)
            j, comment = i - 1, []
            while j >= 0 and lines[j].strip().startswith("//"):
                comment.insert(0, lines[j].strip()[2:].strip())
                j -= 1
            depth, body, k = 1, [], i + 1
            while k < len(lines) and depth:
                depth += lines[k].count("{") - lines[k].count("}")
                body.append(lines[k])
                k += 1
            members, virtual, methods = [], False, []
            d = 0
            for line in body:
                s = line.split("//")[0].strip()
                if d == 0:
                    if "virtual" in s:
                        virtual = True
                    mm = re.match(r"^((?:const\s+)?[A-Za-z_]\w*(?:\s*\*)*)\s+(\**)\s*([A-Za-z_]\w*)\s*(?:\[([^\]]+)\])?\s*;$", s)
                    if mm and "(" not in s:
                        typ = (mm.group(1) + mm.group(2)).replace(" ", "")
                        count = int(mm.group(4), 0) if mm.group(4) else 1
                        members.append((typ, mm.group(3), count))
                    fm = re.search(r"\b(f_\w+|sub_[0-9A-Fa-f]+)\s*\(", s)
                    if fm:
                        methods.append(fm.group(1))
                d += s.count("{") - s.count("}")
            structs[name] = dict(file=path.relative_to(include_dir).as_posix(), comment=" ".join(comment),
                                 base=base, members=members, virtual=virtual, methods=methods)
            i = k
    return structs


def layout(structs):
    """Compute size/align and member offsets (armcc AAPCS: natural alignment, vptr at 0)."""
    done = {"Vec3": (12, 4, [])}
    names_guessed = {}

    def type_info(t):
        if t.endswith("*"):
            return 4, 4
        if t in PRIM:
            return PRIM[t], PRIM[t]
        if t in structs or t in done:
            size, align, _ = solve(t)
            return size, align
        raise KeyError(t)

    def solve(name):
        if name in done:
            return done[name]
        s = structs[name]
        off, align, fields = 0, 1, []
        if s["base"]:
            bsize, balign, _ = solve(s["base"])
            off, align = bsize, balign
        elif s["virtual"]:
            off, align = 4, 4
        for typ, mname, count in s["members"]:
            size, a = type_info(typ)
            off = (off + a - 1) // a * a
            fields.append((off, typ, mname, size * count))
            off += size * count
            align = max(align, a)
        total = (off + align - 1) // align * align if off else (4 if s["virtual"] else 1)
        done[name] = (total, align, fields)
        return done[name]

    out = {}
    for name in structs:
        try:
            out[name] = solve(name)
        except KeyError as e:
            print(f"warning: {name}: unknown type {e}", file=sys.stderr)
    return out


# --------------------------------------------------------------------------- build

def build(atlas_dir, decomp, include_bulk):
    cfg = decomp / "config"
    as_sizes = read_functions(cfg / "as-v1.4" / "functions.csv")
    or_sizes = read_functions(cfg / "or-v1.4" / "functions.csv")
    or_map = read_or_map(cfg / "or-v1.4" / "map.csv")
    descs = matched_descriptions(decomp)

    entries = {}  # key -> entry

    def or_of(module, addr):
        hit = or_map.get((module, addr))
        if not hit:
            return None, None, None
        other, status = hit
        return other, or_sizes.get((module, other)), status

    def put(e):
        key = (e["kind"], e["module"], e.get("as_addr"), e.get("struct"), e.get("offset"))
        old = entries.get(key)
        if old is None or CONF_RANK[e["confidence"]] < CONF_RANK[old["confidence"]]:
            if old:  # keep the better name/description of the other source
                if old["name_real"] and not e["name_real"]:
                    e["name"], e["name_real"] = old["name"], True
                if not e["desc"] or e["desc"].startswith("Matched;"):
                    e["desc"] = old["desc"] or e["desc"]
                e["topic"] = e["topic"] if e["topic"] != "other" else old["topic"]
                e["sources"] = sorted(set(old["sources"]) | set(e["sources"]))
            entries[key] = e
        else:
            old["sources"] = sorted(set(old["sources"]) | set(e["sources"]))
            if e["name_real"] and not old["name_real"]:
                old["name"], old["name_real"] = e["name"], True
            if old["desc"].startswith("Matched;") and e["desc"]:
                old["desc"] = e["desc"]
            if old["topic"] == "other":
                old["topic"] = e["topic"]

    # 1. Atlas verified records
    rec_files = [atlas_dir / "records.json"] + sorted((atlas_dir / "records").glob("*.json"))
    skipped_bulk = Counter()
    for path in rec_files:
        stem = path.stem
        bulk = stem.startswith("auto_")
        recs = json.loads(path.read_text(encoding="utf-8"))["records"]
        for r in recs:
            if r.get("status") not in ("STATIC_VERIFIED", "RUNTIME_VERIFIED"):
                continue
            if r.get("game") not in (None, "ALPHA_SAPPHIRE") or r.get("version") not in (None, "1.4"):
                continue
            if bulk and not include_bulk:
                skipped_bulk[stem] += 1
                continue
            kind = r.get("kind", "function")
            if "address" in r:
                a = r["address"]
                module = module_name(a.get("module", "main"))
                addr = a["value"]
            else:
                # structure records (vtable candidates) give the location in prose:
                # "DllBattle ... module-relative 0xE55D0" / "DllBattle base plus 0xE55D0"
                text = (r.get("summary") or "") + " " + (r.get("pointer_representation") or "")
                m = re.search(r"(Dll\w+?)(?:\.cro)?\b.*?(?:module-relative|base plus)\s+(0x[0-9A-Fa-f]+)", text)
                if not m:
                    print(f"warning: {r['id']}: no address, left out", file=sys.stderr)
                    continue
                module, addr = m.group(1), int(m.group(2), 16)
                if kind == "structure":
                    kind = "global"
            if kind not in ("function", "global", "field"):
                print(f"warning: {r['id']}: kind {kind}, left out", file=sys.stderr)
                continue
            symbol = (r.get("mapping") or {}).get("symbol") or ""
            orig = r.get("original_name") or ""
            real = bool(orig) and not orig.startswith("Unknown")
            name = orig if real else (r.get("name") or symbol)
            other, osize, ostatus = or_of(module, addr)
            summary = r.get("summary") or ""
            topic = (module_topic(module) if module != "code.bin" else None) \
                or (keyword_topic(name) if real else None) \
                or RECORD_FILE_TOPIC.get(stem) or keyword_topic(summary) or "other"
            put(dict(kind=kind, name=name, name_real=real or not re.match(r"^[ftm]\d*_?f?_?[0-9A-F]{8}$", name),
                     symbol=symbol, module=module, as_addr=addr, or_addr=other, or_status=ostatus,
                     size=r.get("size") or as_sizes.get((module, addr)), or_size=osize,
                     confidence="verified", atlas_status=r["status"], topic=topic,
                     desc=one_line(summary) + (" (candidate name)" if real and "candidate" in (r.get("name") or "").lower() else ""),
                     sources=["atlas"]))

    # 2. oras-decomp matched functions
    matched = set()
    with open(cfg / "as-v1.4" / "matched.csv", newline="") as f:
        for row in csv.DictReader(f):
            module, addr = parse_where(row["where"])
            matched.add((module, addr))
            sym = row["symbol"]
            other, osize, ostatus = or_of(module, addr)
            d = descs.get((module, addr))
            topic = (module_topic(module) if module != "code.bin" else None) or keyword_topic(sym + " " + (d or "")) or "other"
            put(dict(kind="function", name=sym, name_real=not re.match(r"^(f_\w+_|sub_)[0-9A-F]{8}$", sym),
                     symbol=sym, module=module, as_addr=addr, or_addr=other, or_status=ostatus,
                     size=as_sizes.get((module, addr)), or_size=osize, confidence="matched", topic=topic,
                     desc=one_line(d) if d else "Matched; purpose not yet described.",
                     sources=["oras-decomp"]))

    # 3. symbols.txt (named symbols; e.g. operator delete and its CRO import veneers)
    for line in (cfg / "as-v1.4" / "symbols.txt").read_text(encoding="utf-8").splitlines():
        m = re.match(r"\s*(\S+)\s*=\s*(?:(\w+):)?(0x[0-9A-Fa-f]+)\s*(?:#\s*(.*))?$", line)
        if not m:
            continue
        sym, module, addr, comment = m.group(1), m.group(2) or "code.bin", int(m.group(3), 16), m.group(4) or ""
        other, osize, ostatus = or_of(module, addr)
        conf = "matched" if (module, addr) in matched else "guessed"
        topic = (module_topic(module) if module != "code.bin" else None) or "other"
        desc = comment or ("Global operator delete." if sym == "_ZdlPv" else "")
        put(dict(kind="function", name=sym, name_real=True, symbol=sym, module=module, as_addr=addr,
                 or_addr=other, or_status=ostatus, size=as_sizes.get((module, addr)), or_size=osize,
                 confidence=conf, topic=topic, desc=one_line(desc) or "Named in oras-decomp symbols.txt.",
                 sources=["oras-decomp"]))

    # 4. Unk_ struct layouts -> fields; their vtables -> globals
    structs = parse_headers(decomp / "include")
    lay = layout(structs)
    matched_syms = set()
    with open(cfg / "as-v1.4" / "matched.csv", newline="") as f:
        for row in csv.DictReader(f):
            matched_syms.add(row["symbol"])
    struct_summary = []
    for sname, s in sorted(structs.items()):
        if sname not in lay:
            continue
        size, align, fields = lay[sname]
        mod_m = re.match(r"Unk_(?:(Dll\w+?|main)_)?(?:vtable_)?([0-9A-F]{8})", sname)
        module = module_name(mod_m.group(1)) if mod_m and mod_m.group(1) else \
            module_name(s["file"].split("/")[0]) if "/" in s["file"] else "code.bin"
        proven = any(m in matched_syms for m in s["methods"])
        # a helper struct (Unk_X_A, _Part, ...) is proven by its parent's matched functions
        if not proven:
            parent = re.sub(r"_(A|B|Part|Inner)$", "", sname)
            proven = parent != sname and any(m in matched_syms for m in structs.get(parent, {}).get("methods", []))
        conf = "matched" if proven else "guessed"
        topic = module_topic(module) or "other"
        struct_summary.append(dict(name=sname, module=module, size=size, header=s["file"], confidence=conf,
                                   topic=topic, desc=one_line(s["comment"]) if s["comment"] else ""))
        for off, typ, mname, fsize in fields:
            if re.match(r"unk_[0-9A-Fa-f]+$", mname):
                continue  # padding, not a known field
            guessed_name = "guess" in s["comment"].lower() or mname.startswith("m_")
            put(dict(kind="field", name=f"{sname}::{mname}", name_real=False, symbol=mname, struct=sname,
                     offset=off, ftype=typ, module=module, as_addr=None, or_addr=None, or_status=None,
                     size=fsize, or_size=None, confidence=conf, topic=topic,
                     desc=f"{typ} at +0x{off:X}" + (" (name guessed)" if guessed_name else ""),
                     sources=["oras-decomp"]))

    # vtables of the classes named in include/ (globals: data address, slots*4 bytes)
    vt_slots = Counter()
    with open(cfg / "as-v1.4" / "vtables.csv", newline="") as f:
        for row in csv.DictReader(f):
            vt_slots[(row["module"], int(row["vtable"], 16))] += 1
    vt_matched = set()
    with open(cfg / "as-v1.4" / "ctors.csv", newline="") as f:
        for row in csv.DictReader(f):
            if (row["module"], int(row["function"], 16)) in matched:
                vt_matched.add((row["module"], int(row["vtable"], 16)))
    inc_text = "\n".join(p.read_text(encoding="utf-8") for p in (decomp / "include").rglob("*.h"))
    for mod, addr in sorted(set(re.findall(r"Unk_(\w+?)_vtable_([0-9A-F]{8})", inc_text))):
        module, a = module_name(mod), int(addr, 16)
        key_mod = "main" if module == "code.bin" else module
        slots = vt_slots.get((key_mod, a)) or vt_slots.get((module, a))
        conf = "matched" if ((key_mod, a) in vt_matched or (module, a) in vt_matched) else "guessed"
        cls = f"Unk_{mod}_vtable_{addr}"
        sdesc = structs.get(cls, {}).get("comment", "")
        put(dict(kind="global", name=f"_ZTV{len(cls)}{cls}", name_real=False, symbol=cls, module=module,
                 as_addr=a, or_addr=None, or_status=None, size=slots * 4 if slots else None, or_size=None,
                 confidence=conf, topic=module_topic(module) or "other",
                 desc=(f"Vtable of {cls}, {slots} slots" if slots else f"Vtable of {cls}") +
                      (f"; {one_line(sdesc, 110)}" if sdesc else "."),
                 sources=["oras-decomp"]))

    modes = {}
    with open(cfg / "as-v1.4" / "functions.csv", newline="") as f:
        for row in csv.DictReader(f):
            modes[(row["module"], int(row["start"], 16))] = row["mode"]
    for e in entries.values():
        if e["kind"] == "function" and e.get("as_addr") is not None:
            e["mode"] = modes.get((e["module"], e["as_addr"]))

    rows = sorted(entries.values(), key=lambda e: (TOPIC_IDS.index(e["topic"]), e["kind"] != "function",
                                                   e["module"] != "code.bin", e["module"], e.get("as_addr") or 0,
                                                   e.get("struct") or "", e.get("offset") or 0))
    return rows, struct_summary, skipped_bulk


# --------------------------------------------------------------------------- outputs

def c_ident(s):
    s = re.sub(r"[^A-Za-z0-9_]", "_", s)
    return re.sub(r"_+", "_", s).strip("_")


def write_header(rows, path):
    out = ["/* oras_mappings.h - generated by tools/generate.py; do not edit.",
           " * Pokemon Alpha Sapphire (AS) / Omega Ruby (OR) v1.4: names, addresses and sizes only.",
           " *",
           " *   ORAS_<SYM>_AS / _OR   code.bin: virtual address. CRO: offset in the module file",
           " *                         (add the module's load base at run time).",
           " *   ORAS_<SYM>_SIZE       bytes (functions: includes the literal pool).",
           " *   ORAS_<SYM>_CONF       ORAS_MATCHED, ORAS_VERIFIED or ORAS_GUESSED.",
           " *   ORAS_<STRUCT>_<FIELD>_OFS  byte offset of a field.",
           " * An OR macro is absent when no Omega Ruby address is known.",
           " * ORAS_ADDR(sym) picks the AS or OR address from ORAS_GAME_OR (define it for OR).",
           " */",
           "#ifndef ORAS_MAPPINGS_H", "#define ORAS_MAPPINGS_H", "",
           "#define ORAS_MATCHED  0", "#define ORAS_VERIFIED 1", "#define ORAS_GUESSED  2", "",
           "#define ORAS_CODE_BIN_BASE 0x00100000u", "",
           "#ifdef ORAS_GAME_OR", "#define ORAS_ADDR(sym) (sym##_OR)", "#else",
           "#define ORAS_ADDR(sym) (sym##_AS)", "#endif", ""]
    conf_macro = {"matched": "ORAS_MATCHED", "verified": "ORAS_VERIFIED", "guessed": "ORAS_GUESSED"}
    seen = set()
    for tid, title, _ in TOPICS:
        topic_rows = [r for r in rows if r["topic"] == tid]
        if not topic_rows:
            continue
        out += ["", f"/* {'=' * 70}", f" * {title}", f" * {'=' * 70} */"]
        for r in topic_rows:
            if r["kind"] == "field":
                base = c_ident(f"ORAS_{r['struct']}_{r['symbol']}").upper()
                if base in seen:
                    continue
                seen.add(base)
                out.append(f"#define {base}_OFS 0x{r['offset']:X} /* {r['ftype']}, {r['size']} B, {r['confidence']} */")
                continue
            sym = r["symbol"] if r["kind"] == "global" else (r["symbol"] or r["name"])
            if r["kind"] == "function" and re.fullmatch(r"k[A-Z]\w*", r["name"]):
                sym = r["name"]  # a candidate name from the Atlas (kIsShiny) reads better than f_00168F48
            ident = c_ident(sym)
            if r["module"] != "code.bin" and not ident.startswith(("f_", "m0", "Unk_")):
                ident = f"{r['module']}_{ident}"
            base = ("ORAS_" + ident + ("_VTABLE" if r["kind"] == "global" else "")).upper()
            if base in seen:
                base = f"{base}_{r['as_addr']:08X}"
            seen.add(base)
            out.append(f"/* {r['module']} {r['kind']}: {r['name'][:80]} - {r['desc'][:110]} */".replace("*/ ", "* / "))
            out.append(f"#define {base}_AS 0x{r['as_addr']:08X}u")
            if r["or_addr"] is not None:
                out.append(f"#define {base}_OR 0x{r['or_addr']:08X}u")
            if r["size"]:
                out.append(f"#define {base}_SIZE 0x{r['size']:X}u")
            out.append(f"#define {base}_CONF {conf_macro[r['confidence']]}")
    out += ["", "#endif /* ORAS_MAPPINGS_H */", ""]
    path.write_text("\n".join(out), encoding="utf-8", newline="\n")


CSS = """
:root{--bg:#fbfaf7;--fg:#1d1d1b;--mute:#6b6a66;--line:#e4e1da;--acc:#3b5bdb;--m:#2b8a3e;--v:#1971c2;--g:#b35c00}
@media(prefers-color-scheme:dark){:root{--bg:#161615;--fg:#ecebe7;--mute:#9b9a95;--line:#2d2c2a;--acc:#91a7ff;--m:#69db7c;--v:#74c0fc;--g:#ffa94d}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,-apple-system,Segoe UI,sans-serif}
header{border-bottom:1px solid var(--line);padding:14px 24px;display:flex;gap:18px;align-items:baseline;flex-wrap:wrap}
header a.home{font-weight:650;color:var(--fg);text-decoration:none}nav a{margin-right:12px;color:var(--mute);text-decoration:none}
nav a.on{color:var(--fg);font-weight:600}main{padding:20px 24px;max-width:1500px}h1{font-size:24px;margin:4px 0 6px}
p.lead{color:var(--mute);margin:0 0 16px;max-width:820px}a{color:var(--acc)}
table{border-collapse:collapse;width:100%;font-size:13px}th,td{text-align:left;padding:5px 8px;border-bottom:1px solid var(--line);vertical-align:top}
th{position:sticky;top:0;background:var(--bg);font-weight:600;cursor:pointer;white-space:nowrap}
td.mono,code{font-family:ui-monospace,Consolas,monospace;font-size:12.5px}td.mono{white-space:nowrap}
td.name{white-space:normal;word-break:break-all;min-width:160px;max-width:280px}td.desc{min-width:320px}
.c{font-size:11.5px;font-weight:600;padding:1px 6px;border-radius:9px;border:1px solid currentColor}
.c-matched{color:var(--m)}.c-verified{color:var(--v)}.c-guessed{color:var(--g)}
.tools{display:flex;gap:10px;margin:0 0 12px;flex-wrap:wrap;align-items:center}.tools input,.tools select{font:inherit;padding:5px 8px;border:1px solid var(--line);background:var(--bg);color:var(--fg);border-radius:6px}
.tools input{min-width:280px}.count{color:var(--mute);font-size:13px}
.cards{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:12px;margin:18px 0}
.card{border:1px solid var(--line);border-radius:8px;padding:12px 14px;text-decoration:none;color:var(--fg)}.card:hover{border-color:var(--acc)}
.card b{display:block;font-size:16px}.card span{color:var(--mute);font-size:13px}.card .n{font-size:22px;font-weight:650;margin-top:6px}
pre{background:color-mix(in srgb,var(--line) 45%,transparent);padding:10px 14px;border-radius:8px;overflow:auto;max-width:820px}
article.guide{max-width:860px}article.guide h1{font-size:28px}article.guide h2{margin-top:30px;padding-top:6px;border-top:1px solid var(--line)}
article.guide table{margin:8px 0 14px;font-size:13.5px}article.guide img{max-width:100%;border:1px solid var(--line);border-radius:8px}
blockquote{margin:12px 0;padding:8px 14px;border-left:3px solid var(--acc);background:color-mix(in srgb,var(--acc) 8%,transparent);border-radius:0 8px 8px 0}
p.edit{margin-top:34px;padding-top:12px;border-top:1px solid var(--line);font-size:13.5px}
.mods{display:grid;grid-template-columns:repeat(auto-fill,minmax(340px,1fr));gap:14px}
.mod{border:1px solid var(--line);border-radius:10px;padding:14px 16px}.mod h3{margin:0 0 4px;font-size:17px}.mod p{margin:6px 0}
.mod .meta{color:var(--mute);font-size:13px}.mod.soon,.mod.bad{opacity:.75}
.tag{display:inline-block;font-size:11.5px;font-weight:600;padding:1px 8px;margin:0 6px 4px 0;border-radius:9px;border:1px solid var(--line)}
.tag.warn{color:var(--g);border-color:currentColor;text-transform:uppercase;letter-spacing:.02em}
.warns{margin:6px 0;padding-left:18px;font-size:13px;color:var(--mute)}.links{font-size:13.5px}
.filters button{font:inherit;font-size:13px;padding:5px 10px;border:1px solid var(--line);background:var(--bg);color:var(--fg);cursor:pointer}
.filters span{display:inline-flex}.filters span button:first-child{border-radius:6px 0 0 6px}.filters span button:last-child{border-radius:0 6px 6px 0}
.filters button.on{background:var(--acc);color:#fff;border-color:var(--acc)}
a.button{display:inline-block;background:var(--acc);color:#fff;padding:6px 14px;border-radius:6px;text-decoration:none;font-weight:600;margin-right:10px}
.muted{color:var(--mute)}footer{padding:20px 24px;color:var(--mute);font-size:12.5px;border-top:1px solid var(--line);margin-top:24px}
"""

JS = """
const $=id=>document.getElementById(id);const q=$('q'),k=$('k'),c=$('c'),n=$('n');
const rows=[...document.querySelectorAll('table.f tbody tr')];
function f(){if(!q)return;const t=q.value.toLowerCase();let v=0;for(const r of rows){const ok=(!t||r.dataset.s.includes(t))&&(!k||!k.value||r.dataset.k===k.value)&&(!c||!c.value||r.dataset.c===c.value);r.hidden=!ok;if(ok)v++}if(n)n.textContent=v+' of '+rows.length}
[q,k,c].forEach(e=>e&&e.addEventListener('input',f));f();
document.querySelectorAll('th').forEach(th=>th.addEventListener('click',()=>{const i=th.cellIndex,tb=th.closest('table').tBodies[0];const d=th.dataset.d=th.dataset.d==='1'?'-1':'1';
[...tb.rows].sort((a,b)=>a.cells[i].textContent.localeCompare(b.cells[i].textContent,undefined,{numeric:true})*d).forEach(r=>tb.appendChild(r))}));
"""

MODDING_URL = "modding.html"
NAV = [("index", "Start"), ("mods", "Mods"), ("modding", "Modding guide"), ("data", "Game data"), ("functions", "Functions"),
       ("host", "Host guide"), ("contributing", "Contributing"), ("internals", "Decomp internals")]


def page(title, nav_on, body):
    nav = " ".join(f'<a href="{p}.html"{" class=on" if p == nav_on else ""}>{html.escape(n)}</a>' for p, n in NAV)
    return f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{html.escape(title)} · oras-modkit</title><link rel="stylesheet" href="style.css"></head>
<body><header><a class="home" href="index.html">oras-modkit</a><nav>{nav}</nav></header>
<main>{body}</main>
<footer>Generated by tools/generate.py from the eonRS Atlas, oras-decomp, the mod kit's own table definitions and the guides in docs/*.md.
Names, addresses and sizes only: no game code, data or assets. Something wrong? <a href="contributing.html">Fix it</a>.
Pokémon is a trademark of Nintendo, Creatures and GAME FREAK; this project is not affiliated with them.</footer></body></html>
"""


def fmt_addr(r, which):
    if r["kind"] == "field":
        return f"{html.escape(r['struct'])}+0x{r['offset']:X}" if which == "as" else "same layout"
    a = r["as_addr"] if which == "as" else r["or_addr"]
    if a is None:
        return '<span class="muted">—</span>'
    s = f"0x{a:08X}"
    if which == "or" and r.get("or_status") == "differs":
        s += ' <span class="muted" title="the code differs between AS and OR">≠</span>'
    return s


def patch_cell(r):
    if r["module"] != "code.bin":
        return (f'<span class="muted" title="In the {html.escape(r["module"])} CRO: Luma3DS code patches reach code.bin only">'
                f'{html.escape(r["module"])}</span>')
    if r["or_addr"] is None:
        return '<span title="code.bin, but no Omega Ruby address is known">code.bin (AS only)</span>'
    return '<b title="Name it as target in code/*.toml">code.bin</b>'


def write_area(docs, aid, title, blurb, rows):
    trs = []
    for r in rows:
        what = humanize(r["name"])
        note = clean_note(r["desc"])
        s = " ".join([r["name"], what, note, r["module"],
                      f"{r['as_addr']:08x}", f"{r['or_addr']:08x}" if r["or_addr"] is not None else ""]).lower()
        trs.append(
            f'<tr data-c="{r["confidence"]}" data-s="{html.escape(s)}"><td class="mono name">{html.escape(r["name"])}</td>'
            f'<td class="desc">{html.escape(what)}' + (f'<br><span class="muted">{html.escape(note)}</span>' if note else "") + "</td>"
            f'<td class="mono">{fmt_addr(r, "as")}</td><td class="mono">{fmt_addr(r, "or")}</td>'
            f'<td class="mono">{("0x%X" % r["size"]) if r["size"] else "—"}</td><td>{r.get("mode") or "—"}</td>'
            f'<td>{patch_cell(r)}</td><td><span class="c c-{r["confidence"]}">{r["confidence"]}</span></td></tr>')
    body = f"""<h1>{html.escape(title)}</h1><p class="lead">{html.escape(blurb)}</p>
<p class="muted">Names with a <code>k</code> prefix are the community's names for these functions. A <b>code.bin</b> function can be the
<code>target</code> of a <a href="{MODDING_URL}#codetoml">code patch</a>; one in a CRO (DllBattle, DllField, …) cannot, because Luma3DS patches
code.bin only. Thumb functions cannot take a hook.</p>
<div class="tools"><input id="q" placeholder="Filter: name, address, what it does" autofocus>
<select id="c"><option value="">All confidence</option><option>matched</option><option>verified</option><option>guessed</option></select>
<span class="count" id="n"></span></div>
<table class="f"><thead><tr><th>Name</th><th>What it does</th><th>AS address</th><th>OR address</th><th>Size</th><th>Mode</th><th>Lives in</th><th>Confidence</th></tr></thead>
<tbody>{''.join(trs)}</tbody></table><script src="table.js"></script>"""
    (docs / f"{aid}.html").write_text(page(title, "functions", body), encoding="utf-8")


def write_data_page(docs, schema):
    parts = ["""<h1>Game data you can edit</h1>
<p class="lead">Everything a <code>data/*.toml</code> file in a mod can change, without writing code. The mod kit reads these tables from
your own game, applies your edits and rebuilds the files. Field names and the values they accept come straight from the mod kit,
so this page is always current. Values that name something (a type, an ability, a move, an item) take the English name or the number.</p>
<p>Jump to: """ + " · ".join(f'<a href="#{html.escape(t["section"])}-{i}">{html.escape(t["what"].split(":")[0].split(" (")[0].split(";")[0])}</a>'
                         for i, t in enumerate(schema["tables"])) + ' · <a href="#text">Text</a></p>']
    for i, t in enumerate(schema["tables"]):
        name = t["what"].split(":")[0].split(" (")[0].split(";")[0]
        parts.append(f'<h2 id="{html.escape(t["section"])}-{i}">{html.escape(name)}</h2>'
                     f'<p>{html.escape(t["what"])}. In <code>[{html.escape(t["section"])}.&lt;key&gt;]</code>, the key is the '
                     f'{html.escape(t["key"])}. Game file <code>{html.escape(t["garc"])}</code>'
                     + (f', {t["record"]}-byte records' if t.get("record") else "") + ".</p>")
        if t["fields"]:
            trs = "".join(
                f'<tr><td class="mono">{html.escape(f["name"])}</td><td>{html.escape(f["type"])}'
                + (f' <span class="muted">· {html.escape(f["names"])} name or number</span>' if f.get("names") else "")
                + f'</td><td class="mono">{"—" if f.get("offset") is None else "0x%02X" % f["offset"]}</td><td class="mono">{html.escape(", ".join(f.get("aliases") or [])) or "—"}</td></tr>'
                for f in t["fields"])
            parts.append(f'<table><thead><tr><th>Field</th><th>Value</th><th>Offset</th><th>Also accepted as</th></tr></thead><tbody>{trs}</tbody></table>')
    tx = schema["text"]
    trs = "".join(f'<tr><td class="mono">{n}</td><td>{html.escape(w)}</td></tr>' for n, w in tx["files"])
    parts.append(f"""<h2 id="text">Text</h2>
<p>Any line of any text file can be replaced with <code>[text.game.&lt;file&gt;]</code> (menus, names, descriptions: {html.escape(tx["game"])})
or <code>[text.story.&lt;file&gt;]</code> (dialogue: {html.escape(tx["story"])}). Languages: {html.escape(", ".join(tx["languages"]))}.
Run <code>oras-mod text --game … --file 14</code> to list a file's lines with their numbers. Files you will want most often:</p>
<table><thead><tr><th>Game text file</th><th>Contents</th></tr></thead><tbody>{trs}</tbody></table>""")
    (docs / "data.html").write_text(page("Game data", "data", "\n".join(parts)), encoding="utf-8")


def write_internals(docs, rows):
    by_topic = defaultdict(list)
    for r in rows:
        by_topic[r["topic"]].append(r)
    cards = []
    for tid, title, blurb in TOPICS:
        if not by_topic[tid]:
            continue
        cnt = Counter(r["kind"] for r in by_topic[tid])
        cards.append(f'<a class="card" href="internals-{tid}.html"><b>{html.escape(title)}</b><span>{html.escape(blurb)}</span>'
                     f'<div class="n">{len(by_topic[tid])}</div><span>{cnt["function"]} functions · {cnt["global"]} globals · {cnt["field"]} fields</span></a>')
        trs = []
        for r in by_topic[tid]:
            s = " ".join([r["name"], r["symbol"] or "", r["module"], r["desc"],
                          f"{r['as_addr']:08x}" if r["as_addr"] is not None else "",
                          f"{r['or_addr']:08x}" if r["or_addr"] is not None else ""]).lower()
            trs.append(
                f'<tr data-k="{r["kind"]}" data-c="{r["confidence"]}" data-s="{html.escape(s)}">'
                f'<td class="mono name" title="{html.escape(r["symbol"] or "")}">{html.escape(r["name"])}</td><td>{r["kind"]}</td><td class="mono">{fmt_addr(r, "as")}</td>'
                f'<td class="mono">{fmt_addr(r, "or")}</td><td class="mono">{("0x%X" % r["size"]) if r["size"] else "—"}</td>'
                f'<td>{html.escape(r["module"])}</td><td><span class="c c-{r["confidence"]}">{r["confidence"]}</span></td>'
                f'<td class="desc">{html.escape(r["desc"])}</td></tr>')
        body = f"""<p><a href="internals.html">← Decomp internals</a></p><h1>{html.escape(title)} internals</h1><p class="lead">{html.escape(blurb)}</p>
<div class="tools"><input id="q" placeholder="Filter by name, address, module, description" autofocus>
<select id="k"><option value="">All kinds</option><option>function</option><option>global</option><option>field</option></select>
<select id="c"><option value="">All confidence</option><option>matched</option><option>verified</option><option>guessed</option></select>
<span class="count" id="n"></span></div>
<table class="f"><thead><tr><th>Name</th><th>Kind</th><th>AS</th><th>OR</th><th>Size</th><th>Module</th><th>Confidence</th><th>Description</th></tr></thead>
<tbody>{''.join(trs)}</tbody></table><script src="table.js"></script>"""
        (docs / f"internals-{tid}.html").write_text(page(f"{title} internals", "internals", body), encoding="utf-8")
    conf = Counter(r["confidence"] for r in rows)
    body = f"""<h1>Decomp internals</h1>
<p class="lead">Everything else the decompilation and the Atlas know: placeholder-named functions (<code>f_…</code>, <code>sub_…</code>),
machine-code clones and thunks, small accessors, vtables and struct field offsets. Useful when you read disassembly or work on
oras-decomp; most mods never need it. {len(rows)} entries: {conf['matched']} matched, {conf['verified']} verified, {conf['guessed']} guessed.</p>
<div class="cards">{''.join(cards)}</div>
<h2>Confidence</h2>
<p><span class="c c-matched">matched</span> oras-decomp compiles the function from C++ to the game's exact bytes (for a field or vtable: used by such a function).<br>
<span class="c c-verified">verified</span> the eonRS Atlas verified the entry statically or in the running game.<br>
<span class="c c-guessed">guessed</span> a layout or address in oras-decomp's headers that no matched function proves yet.</p>
<p>CRO entries are offsets in the module file: add the base the CRO was loaded at. Function sizes include the literal pool.
All of it is also in <a href="mappings.json">mappings.json</a> and <code>include/oras_mappings.h</code>.</p>"""
    (docs / "internals.html").write_text(page("Decomp internals", "internals", body), encoding="utf-8")


# --------------------------------------------------------------------------- markdown pages
# The guides are Markdown in docs/*.md so anyone can edit them on GitHub; they are rendered
# here with the site's look. Only the subset the guides use: headings, paragraphs, lists,
# fenced code, tables, block quotes, images, links, `code`, **bold** and *italic*.

REPO_URL = "https://github.com/lovinitvernon/oras-modkit"
GUIDES = [  # (source in docs/, page, title in the nav)
    ("modding.md", "modding", "Modding guide"),
    ("host.md", "host", "Host guide"),
    ("contributing.md", "contributing", "Contributing"),
]


def slug(text):
    s = re.sub(r"<[^>]+>", "", text).lower()
    s = re.sub(r"[^\w\- ]", "", s)
    return s.strip().replace(" ", "-")


def md_inline(text):
    codes = []

    def keep(m):
        codes.append(f"<code>{html.escape(m.group(1))}</code>")
        return f"\x00{len(codes) - 1}\x00"

    p = html.escape(re.sub(r"`([^`]+)`", keep, text), quote=False)

    def link(m, image=False):
        label, url = m.group(1), m.group(2)
        if not re.match(r"^[a-z]+:|^#", url):
            path, _, frag = url.partition("#")
            name = path.rsplit("/", 1)[-1]
            if any(name == g[0] for g in GUIDES) and "/" not in path.strip("./"):
                url = name[:-3] + ".html" + (f"#{frag}" if frag else "")
            elif not path.startswith("screenshots/") and not image:
                # a file or folder of the repository: show it on GitHub
                target = re.sub(r"^(\./)+", "", path)
                target = target[3:] if target.startswith("../") else "docs/" + target
                kind = "blob" if re.search(r"\.\w+$", target) else "tree"
                url = f"{REPO_URL}/{kind}/main/{target}" + (f"#{frag}" if frag else "")
        if image:
            return f'<img src="{html.escape(url)}" alt="{label}">'
        return f'<a href="{html.escape(url)}">{label}</a>'

    p = re.sub(r"!\[([^\]]*)\]\(([^)\s]+)\)", lambda m: link(m, True), p)
    p = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", link, p)
    p = re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", p)
    p = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<i>\1</i>", p)
    return re.sub("\x00(\\d+)\x00", lambda m: codes[int(m.group(1))], p)


def md_to_html(src):
    lines = src.replace("\r\n", "\n").split("\n")
    out, i, title = [], 0, None
    para = []

    def flush():
        if para:
            out.append("<p>" + md_inline(" ".join(para)) + "</p>")
            para.clear()

    while i < len(lines):
        line = lines[i]
        s = line.strip()
        if s.startswith("```"):
            flush()
            lang = s[3:].strip()
            code = []
            i += 1
            while i < len(lines) and not lines[i].strip().startswith("```"):
                code.append(lines[i])
                i += 1
            out.append(f'<pre><code class="{html.escape(lang)}">' + html.escape("\n".join(code)) + "</code></pre>")
            i += 1
            continue
        m = re.match(r"^(#{1,4})\s+(.*)$", s)
        if m:
            flush()
            level, text = len(m.group(1)), m.group(2)
            inner = md_inline(text)
            if level == 1 and title is None:
                title = re.sub(r"<[^>]+>", "", inner)
            out.append(f'<h{level} id="{slug(inner)}">{inner}</h{level}>')
            i += 1
            continue
        if s.startswith("|") and i + 1 < len(lines) and re.match(r"^\|?\s*:?-{2,}", lines[i + 1].strip()):
            flush()
            cells = lambda r: [c.strip() for c in r.strip().strip("|").split("|")]
            head = cells(s)
            rows = []
            i += 2
            while i < len(lines) and lines[i].strip().startswith("|"):
                rows.append(cells(lines[i]))
                i += 1
            out.append("<table><thead><tr>" + "".join(f"<th>{md_inline(c)}</th>" for c in head) + "</tr></thead><tbody>"
                       + "".join("<tr>" + "".join(f"<td>{md_inline(c)}</td>" for c in r) + "</tr>" for r in rows)
                       + "</tbody></table>")
            continue
        m = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", line)
        if m:
            flush()
            ordered = m.group(2)[0].isdigit()
            items = []
            while i < len(lines):
                m = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", lines[i])
                if m and (m.group(2)[0].isdigit()) == ordered:
                    items.append(m.group(3))
                elif lines[i].startswith("  ") and lines[i].strip() and items:
                    items[-1] += " " + lines[i].strip()  # continuation line
                else:
                    break
                i += 1
            tag = "ol" if ordered else "ul"
            out.append(f"<{tag}>" + "".join(f"<li>{md_inline(t)}</li>" for t in items) + f"</{tag}>")
            continue
        if s.startswith(">"):
            flush()
            quote = []
            while i < len(lines) and lines[i].strip().startswith(">"):
                quote.append(lines[i].strip()[1:].strip())
                i += 1
            out.append('<blockquote>' + md_inline(" ".join(quote)) + "</blockquote>")
            continue
        if not s:
            flush()
        else:
            para.append(s)
        i += 1
    flush()
    return title, "\n".join(out)


def write_guides(docs):
    for src, name, nav_title in GUIDES:
        path = docs / src
        if not path.is_file():
            continue
        title, body = md_to_html(path.read_text(encoding="utf-8"))
        foot = (f'<p class="edit"><a href="{REPO_URL}/edit/main/docs/{src}">Edit this page on GitHub</a> · '
                f'<a href="contributing.html">How to contribute</a></p>')
        (docs / f"{name}.html").write_text(
            page(title or nav_title, name, f'<article class="guide">{body}{foot}</article>'), encoding="utf-8")


MODS_JS = r"""
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const GAME={as:'Alpha Sapphire',or:'Omega Ruby',both:'AS + OR'};
let all=[],warnText={},kind='',game='';
function card(m){
  if(m.status==='coming_soon')return `<section class="mod soon"><h3><a href="${esc(m.url)}">${esc(m.repo)}</a></h3><p class="muted">Coming soon: no release yet.</p></section>`;
  if(m.status!=='ok')return `<section class="mod bad"><h3><a href="${esc(m.url)}">${esc(m.repo)}</a></h3><p class="muted">Bad package: ${esc(m.reason)}</p></section>`;
  const w=(m.warnings||[]);
  return `<section class="mod"><h3>${esc(m.name)}</h3>
<p class="meta">Version ${esc(m.version)} by ${esc(m.author)} · ${esc(GAME[m.game]||m.game)}${m.license?' · '+esc(m.license):''}</p>
<p class="tags">${(m.types||[]).map(t=>`<span class="tag">${esc(t)}</span>`).join('')}${w.map(x=>`<span class="tag warn">${esc(x.replace(/_/g,' '))}</span>`).join('')}</p>
${m.description?`<p>${esc(m.description)}</p>`:''}
${w.length?`<ul class="warns">${w.map(x=>`<li>${esc(warnText[x]||x)}</li>`).join('')}<li>Community mods are not reviewed by anyone.</li></ul>`:'<ul class="warns"><li>Community mods are not reviewed by anyone.</li></ul>'}
${(m.dependencies||[]).length?`<p class="muted">Needs: ${m.dependencies.map(esc).join(', ')}</p>`:''}
<p class="links"><a href="${esc(m.url)}">Source</a> · <a href="${esc(m.release_url)}">Release ${esc(m.release)}</a> · <a href="${esc(m.download)}">Download .zip</a> <span class="muted">(${(m.size/1024).toFixed(0)} KB)</span></p></section>`;
}
function show(){
  const q=document.getElementById('q').value.toLowerCase();
  const list=all.filter(m=>(!kind||(m.types||[]).includes(kind))&&(!game||m.game===game||m.game==='both')&&
    (!q||[m.name,m.author,m.id,m.description,m.repo].join(' ').toLowerCase().includes(q)));
  document.getElementById('list').innerHTML=list.map(card).join('')||'<p class="muted">No mods match.</p>';
}
document.querySelectorAll('.filters button').forEach(b=>b.addEventListener('click',()=>{
  const g=b.dataset.group;document.querySelectorAll(`.filters button[data-group="${g}"]`).forEach(x=>x.classList.toggle('on',x===b));
  if(g==='kind')kind=b.dataset.v;else game=b.dataset.v;show();}));
document.getElementById('q').addEventListener('input',show);
fetch('hub/resolved.json',{cache:'no-cache'}).then(r=>r.json()).then(d=>{
  all=(d.mods||[]).sort((a,b)=>(a.status!=='ok')-(b.status!=='ok')||String(a.name||a.repo).localeCompare(b.name||b.repo));
  warnText=d.warnings||{};
  const n=all.filter(m=>m.status==='ok').length;
  document.getElementById('count').textContent=n?`${n} mod${n===1?'':'s'} listed${d.updated?', checked '+new Date(d.updated).toLocaleString():''}.`:'No mods listed yet. Be the first: submit yours.';
  show();
}).catch(()=>{document.getElementById('count').textContent='Could not load the list.';});
"""


def write_mods_page(docs):
    submit = f"{REPO_URL}/issues/new?template=submit-mod.yml"
    body = f"""<h1>Community mods</h1>
<p class="lead">Mods made by the community. Nobody reviews them: read each mod's warnings and install only what you trust.
To install one, download its .zip and unzip it into your <code>mods/</code> folder (or drop it on the eonRS launcher's Mods page),
then <a href="modding.html#building">build</a>.</p>
<p><a class="button" href="{submit}">Submit a mod</a> <a href="{REPO_URL}/tree/main/hub#readme">How the list works</a> ·
<a href="{REPO_URL}/issues/new?template=report-mod.yml">Report a mod</a></p>
<p id="count" class="muted">Loading…</p>
<div class="tools filters">
<input id="q" placeholder="Search mods">
<span><button data-group="kind" data-v="" class="on">All</button><button data-group="kind" data-v="data">Data</button><button data-group="kind" data-v="assets">Assets</button><button data-group="kind" data-v="code">Code</button></span>
<span><button data-group="game" data-v="" class="on">Both games</button><button data-group="game" data-v="as">Alpha Sapphire</button><button data-group="game" data-v="or">Omega Ruby</button></span>
</div>
<div id="list" class="mods"></div>
<script src="mods.js"></script>"""
    (docs / "mods.js").write_text(MODS_JS.strip() + "\n", encoding="utf-8")
    (docs / "mods.html").write_text(page("Community mods", "mods", body), encoding="utf-8")


def write_site(rows, struct_summary, docs, schema):
    docs.mkdir(parents=True, exist_ok=True)
    for old in docs.glob("*.html"):
        old.unlink()
    (docs / "style.css").write_text(CSS.strip() + "\n", encoding="utf-8")
    (docs / "table.js").write_text(JS.strip() + "\n", encoding="utf-8")
    (docs / ".nojekyll").write_text("", encoding="utf-8")
    useful = defaultdict(list)
    internals = []
    for r in rows:
        if r.get("area"):
            useful[r["area"]].append(r)
        else:
            internals.append(r)
    for aid, title, blurb in AREAS:
        useful[aid].sort(key=lambda r: (r["module"] != "code.bin", humanize(r["name"]).lower()))
        write_area(docs, aid, title, blurb, useful[aid])
    write_data_page(docs, schema)
    write_internals(docs, internals)
    write_guides(docs)
    write_mods_page(docs)

    n_fields = sum(len(t["fields"]) for t in schema["tables"])
    cards = "".join(
        f'<a class="card" href="{aid}.html"><b>{html.escape(title)}</b><span>{html.escape(blurb)}</span>'
        f'<div class="n">{len(useful[aid])}</div><span>{sum(r["module"] == "code.bin" for r in useful[aid])} patchable in code.bin</span></a>'
        for aid, title, blurb in AREAS)
    index = f"""<h1>Mod Pokémon Alpha Sapphire &amp; Omega Ruby</h1>
<p class="lead">oras-modkit builds Luma3DS mods for AS/OR v1.4 from small TOML files: change Pokémon, moves, items, trainers,
wild encounters and text, swap in your own files, or patch the game's code. It reads your own game dump; nothing of the game is
in this project.</p>
<div class="cards">
<a class="card" href="{MODDING_URL}"><b>1. The modding guide</b><span>Install, the mod format, building, putting the result on your SD card.</span></a>
<a class="card" href="data.html"><b>2. Game data you can edit</b><span>{len(schema['tables'])} tables, {n_fields} named fields and the text files: no code needed.</span></a>
<a class="card" href="mods.html"><b>Community mods</b><span>Browse mods others have shared, or submit yours.</span></a>
<a class="card" href="functions.html"><b>3. Game functions</b><span>{sum(len(v) for v in useful.values())} named functions to patch or hook from code/*.toml.</span></a>
</div>
<h2>A whole mod in two files</h2>
<pre><code># mods/torchic-buff/mod.toml
id = "torchic-buff"
name = "Torchic buff"
version = "1.0.0"
game = "both"
type = "data"

# mods/torchic-buff/data/pokemon.toml
[pokemon.Torchic]
base_speed = 70
ability2 = "Speed Boost"</code></pre>
<pre><code>oras-mod build --game "Alpha Sapphire.3ds" --update "v1.4 update.cia" --mods mods/ --out build/</code></pre>
<p>Copy <code>build/luma</code> to the SD card and turn on <b>Enable game patching</b> in the Luma3DS menu.</p>
<h2>Help make it better</h2>
<p>The guides are community-managed: anyone can fix or add to them with a pull request. See <a href="contributing.html">Contributing</a>.
Building something that loads these mods, like a launcher or a runtime? The <a href="host.html">host guide</a> says what it must do.</p>"""
    (docs / "index.html").write_text(page("ORAS modding", "index", index), encoding="utf-8")

    functions = f"""<h1>Game functions</h1>
<p class="lead">Named functions, grouped by what they do. Use a name as the <code>target</code> of a
<a href="modding.html#codetoml">code patch</a> and the kit picks the Alpha Sapphire or Omega Ruby address for you.</p>
<div class="cards">{cards}</div>
<p class="muted">Looking for <code>f_…</code> functions, vtables or struct offsets? They are on the <a href="internals.html">decomp internals</a> pages
({len(internals)} entries). The C header <code>include/oras_mappings.h</code> and <a href="mappings.json">mappings.json</a> have everything.</p>"""
    (docs / "functions.html").write_text(page("Game functions", "functions", functions), encoding="utf-8")



def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--atlas", type=Path, default=ROOT.parent / "eonRS-git" / "config" / "as-v1.4" / "knowledge")
    ap.add_argument("--decomp", type=Path, default=ROOT.parent / "oras-decomp")
    ap.add_argument("--include-bulk", action="store_true", help="also list the Atlas's auto_clones/auto_thunks records")
    ap.add_argument("--counts", action="store_true", help="print the topic counts and write nothing")
    args = ap.parse_args()

    rows, structs, skipped = build(args.atlas, args.decomp, args.include_bulk)
    for r in rows:
        r["area"] = modder_area(r)
    print("modder functions:", dict(Counter(r["area"] for r in rows if r["area"])))
    by = defaultdict(Counter)
    for r in rows:
        by[r["topic"]][r["kind"]] += 1
        by[r["topic"]][r["confidence"]] += 1
    print(f"{'topic':<22}{'total':>7}{'func':>7}{'glob':>7}{'field':>7}{'match':>7}{'verif':>7}{'guess':>7}")
    for tid, title, _ in TOPICS:
        c = by[tid]
        print(f"{title:<22}{c['function'] + c['global'] + c['field']:>7}{c['function']:>7}{c['global']:>7}{c['field']:>7}"
              f"{c['matched']:>7}{c['verified']:>7}{c['guessed']:>7}")
    print(f"{'total':<22}{len(rows):>7}")
    if skipped:
        print("left out (bulk Atlas records, --include-bulk to add):", dict(skipped))
    if args.counts:
        return

    data = [{k: v for k, v in r.items() if k not in ("name_real",)} for r in rows]
    (ROOT / "docs").mkdir(exist_ok=True)
    payload = {"game": "Pokemon Alpha Sapphire / Omega Ruby", "version": "1.4",
               "note": "Names, addresses and sizes only; no game bytes or assets.",
               "entries": data, "structs": structs}
    (ROOT / "data").mkdir(exist_ok=True)
    text = json.dumps(payload, indent=1, ensure_ascii=False)
    (ROOT / "data" / "mappings.json").write_text(text + "\n", encoding="utf-8")
    schema = json.loads((ROOT / "data" / "schema.json").read_text(encoding="utf-8"))
    write_site(rows, structs, ROOT / "docs", schema)
    (ROOT / "docs" / "mappings.json").write_text(text + "\n", encoding="utf-8")
    write_header(rows, ROOT / "include" / "oras_mappings.h")


if __name__ == "__main__":
    main()
