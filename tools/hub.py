"""The community mod hub: hub/mods.json lists GitHub repositories; this script reads each
one's latest release and writes docs/hub/resolved.json, which the site's Mods page shows.

    python -I tools/hub.py resolve              # hub/mods.json -> docs/hub/resolved.json
    python -I tools/hub.py submit EVENT.json    # check a "Submit a mod" issue, add it to hub/mods.json
    python -I tools/hub.py selftest             # checks on packages made in memory

The hub never stores a mod's file and never pins a version: it follows each repository's
latest release (not a draft or pre-release). Set GITHUB_TOKEN to raise the API rate limit.
Standard library only.
"""
import fnmatch
import hashlib
import io
import json
import os
import re
import sys
import tomllib
import urllib.error
import urllib.request
import zipfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = ROOT / "hub" / "mods.json"
RESOLVED = ROOT / "docs" / "hub" / "resolved.json"
API = "https://api.github.com"
MAX_PACKAGE = 64 * 1024 * 1024
NEW_DAYS = 30

MANIFEST_KEYS = {"id", "name", "author", "version", "game", "type", "load_order", "dependencies",
                 "enabled", "language", "description"}

# What a card warns about. Nobody reviews community mods.
WARNINGS = {
    "patches_code": "It patches the game's code (code/).",
    "custom_code": "It carries its own machine code (a blob in code/) that runs on your 3DS.",
    "replaces_files": "It replaces game files or adds files (assets/).",
    "no_license": "Its repository names no licence.",
    "new_repo": f"Its repository or its owner's account is less than {NEW_DAYS} days old.",
}


# --------------------------------------------------------------------------- GitHub

def gh(path, raw=False):
    req = urllib.request.Request(path if path.startswith("http") else API + path)
    req.add_header("Accept", "application/octet-stream" if raw else "application/vnd.github+json")
    req.add_header("User-Agent", "oras-modkit-hub")
    if os.environ.get("GITHUB_TOKEN"):
        req.add_header("Authorization", f"Bearer {os.environ['GITHUB_TOKEN']}")
    with urllib.request.urlopen(req, timeout=60) as r:
        if raw:
            data = r.read(MAX_PACKAGE + 1)
            if len(data) > MAX_PACKAGE:
                raise ValueError(f"the package is over {MAX_PACKAGE // (1024 * 1024)} MB")
            return data
        return json.load(r)


def days_old(iso):
    t = datetime.fromisoformat(iso.replace("Z", "+00:00"))
    return (datetime.now(timezone.utc) - t).days


def latest_release(repo, tag_prefix=None):
    """The newest release that is not a draft or pre-release (and whose tag has the prefix)."""
    if not tag_prefix:
        try:
            return gh(f"/repos/{repo}/releases/latest")
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            raise
    for rel in gh(f"/repos/{repo}/releases?per_page=100"):
        if not rel["draft"] and not rel["prerelease"] and rel["tag_name"].startswith(tag_prefix):
            return rel
    return None


# --------------------------------------------------------------------------- packages

def read_package(data):
    """Check a mod .zip; return (manifest, file list). Raises ValueError with the reason."""
    try:
        z = zipfile.ZipFile(io.BytesIO(data))
    except zipfile.BadZipFile:
        raise ValueError("the release file is not a .zip")
    names = [n for n in z.namelist() if not n.endswith("/")]
    for n in names:
        if n.startswith("/") or ".." in n.split("/") or "\\" in n:
            raise ValueError(f"unsafe path in the zip: {n}")
    if "mod.toml" in names:
        prefix = ""
    else:
        tops = [n for n in names if n.endswith("/mod.toml") and n.count("/") == 1]
        if len(tops) != 1:
            raise ValueError("no mod.toml at the root of the zip or in its one top folder"
                             if not tops else "the zip holds more than one mod")
        prefix = tops[0][: -len("mod.toml")]
    try:
        man = tomllib.loads(z.read(prefix + "mod.toml").decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as e:
        raise ValueError(f"mod.toml: {e}")
    files = [n[len(prefix):] for n in names if n.startswith(prefix)]
    problems = check_manifest(man, files)
    if problems:
        raise ValueError("; ".join(problems))
    return man, files


def types_of(man):
    t = man.get("type")
    return [t] if isinstance(t, str) else list(t or [])


def check_manifest(man, files):
    p = []
    unknown = set(man) - MANIFEST_KEYS
    if unknown:
        p.append("mod.toml: unknown key " + ", ".join(sorted(unknown)))
    mid = man.get("id", "")
    if not isinstance(mid, str) or not re.fullmatch(r"[a-z0-9_-]{1,64}", mid):
        p.append("mod.toml: id must be lowercase a-z, 0-9, - and _")
    for k in ("name", "author", "version"):
        if not isinstance(man.get(k), str) or not man[k].strip():
            p.append(f"mod.toml: {k} is required")
    if man.get("game") not in ("as", "or", "both"):
        p.append("mod.toml: game must be as, or or both")
    types = types_of(man)
    if not types or any(t not in ("data", "assets", "code") for t in types):
        p.append("mod.toml: type must be data, assets and/or code")
    for folder in ("data", "assets", "code"):
        if any(f.startswith(folder + "/") for f in files) and folder not in types:
            p.append(f"{folder}/ is in the zip but type does not include \"{folder}\"")
    return p


def warnings_for(man, files, repo_info, owner_info):
    w = []
    if any(f.startswith("code/") for f in files):
        w.append("patches_code")
    if any(f.startswith("code/") and not f.endswith(".toml") for f in files):
        w.append("custom_code")
    if any(f.startswith("assets/") for f in files):
        w.append("replaces_files")
    if not (repo_info or {}).get("license"):
        w.append("no_license")
    ages = [i.get("created_at") for i in (repo_info, owner_info) if i and i.get("created_at")]
    if any(days_old(a) < NEW_DAYS for a in ages):
        w.append("new_repo")
    return w


# --------------------------------------------------------------------------- resolve

def pick_asset(rel, pattern):
    assets = [a for a in rel.get("assets", []) if a["name"].lower().endswith(".zip")]
    if pattern:
        assets = [a for a in assets if fnmatch.fnmatch(a["name"], pattern)]
    if len(assets) != 1:
        raise ValueError("the release has no .zip" if not assets else
                         "the release has several .zip files: give an asset pattern")
    return assets[0]


def resolve_entry(entry):
    repo = entry["repo"]
    key = repo.lower() + (f"#{entry['tag_prefix']}" if entry.get("tag_prefix") else "") + \
        (f"#{entry['asset']}" if entry.get("asset") else "")
    out = {"key": key, "repo": repo, "url": f"https://github.com/{repo}", "status": "ok"}
    try:
        info = gh(f"/repos/{repo}")
        owner = gh(f"/users/{repo.split('/')[0]}")
        rel = latest_release(repo, entry.get("tag_prefix"))
        if rel is None:
            out.update(status="coming_soon", warnings=[])
            return out
        asset = pick_asset(rel, entry.get("asset"))
        data = gh(asset["url"], raw=True)
        man, files = read_package(data)
        out.update(
            id=man["id"], name=man["name"], author=man["author"], version=man["version"], game=man["game"],
            types=types_of(man), description=man.get("description", ""),
            dependencies=list(man.get("dependencies", [])),
            license=(info.get("license") or {}).get("spdx_id"),
            release=rel["tag_name"], release_url=rel["html_url"], published_at=rel.get("published_at"),
            download=asset["browser_download_url"], size=len(data), sha256=hashlib.sha256(data).hexdigest(),
            warnings=warnings_for(man, files, info, owner),
        )
    except (ValueError, urllib.error.URLError, KeyError) as e:
        out.update(status="bad_package", reason=str(e), warnings=[])
    return out


def resolve():
    listing = json.loads(LIST.read_text(encoding="utf-8"))
    mods = [resolve_entry(e) for e in listing["mods"]]
    seen = {}
    for m in mods:  # a mod id is listed once: the first entry keeps it
        if m.get("id") and m["status"] == "ok":
            if m["id"] in seen:
                m.update(status="bad_package", reason=f"mod id {m['id']} is already listed by {seen[m['id']]}")
            else:
                seen[m["id"]] = m["repo"]
    old = json.loads(RESOLVED.read_text(encoding="utf-8")) if RESOLVED.is_file() else {}
    doc = {"version": 1, "warnings": WARNINGS, "mods": mods}
    if {k: v for k, v in old.items() if k != "updated"} == doc:
        print("resolved.json unchanged")
        return
    doc["updated"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    RESOLVED.parent.mkdir(parents=True, exist_ok=True)
    RESOLVED.write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"resolved {len(mods)} mods: " + ", ".join(f"{m['key']}={m['status']}" for m in mods))


# --------------------------------------------------------------------------- submit

def form_fields(body):
    """GitHub issue forms render as '### Label' then the answer."""
    fields, cur = {}, None
    for line in (body or "").splitlines():
        m = re.match(r"^###\s+(.*)$", line)
        if m:
            cur = m.group(1).strip().lower()
            fields[cur] = []
        elif cur is not None:
            fields[cur].append(line)
    return {k: "\n".join(v).strip() for k, v in fields.items()}


def submit(event_path):
    """Check a submission issue. Prints a reply; exit 0 = listed (hub/mods.json changed), 1 = refused."""
    event = json.loads(Path(event_path).read_text(encoding="utf-8"))
    f = form_fields(event["issue"].get("body", ""))
    repo = re.sub(r"^https?://github\.com/", "", f.get("repository", "")).strip().strip("/")
    repo = repo[:-4] if repo.endswith(".git") else repo
    asset = f.get("asset pattern (optional)", "")
    asset = "" if asset in ("_No response_", "") else asset
    tag_prefix = f.get("tag prefix (optional)", "")
    tag_prefix = "" if tag_prefix in ("_No response_", "") else tag_prefix
    boxes = f.get("checks", "")

    def refuse(why):
        print(f"Not listed: {why}\n\nFix it and edit this issue, or open a new one.")
        sys.exit(1)

    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repo):
        refuse("give the repository as owner/name.")
    if boxes.count("- [x]") + boxes.count("- [X]") < 3:
        refuse("tick all three boxes.")
    listing = json.loads(LIST.read_text(encoding="utf-8"))
    entry = {"repo": repo}
    if tag_prefix:
        entry["tag_prefix"] = tag_prefix
    if asset:
        entry["asset"] = asset
    if any(e["repo"].lower() == repo.lower() and e.get("asset", "") == asset and e.get("tag_prefix", "") == tag_prefix
           for e in listing["mods"]):
        refuse(f"{repo} is already listed.")
    try:
        info = gh(f"/repos/{repo}")
    except urllib.error.HTTPError:
        refuse(f"{repo} was not found. It must be a public GitHub repository.")
    if info.get("private"):
        refuse(f"{repo} is not public.")
    r = resolve_entry(entry)
    if r["status"] == "coming_soon":
        refuse(f"{repo} has no release yet. Publish one with your mod's .zip attached.")
    if r["status"] != "ok":
        refuse(f"the latest release of {repo} has no valid mod: {r.get('reason')}")
    taken = json.loads(RESOLVED.read_text(encoding="utf-8")).get("mods", []) if RESOLVED.is_file() else []
    if any(m.get("id") == r["id"] and m["repo"].lower() != repo.lower() for m in taken):
        refuse(f"a listed mod already has the id {r['id']}.")
    listing["mods"].append(entry)
    LIST.write_text(json.dumps(listing, indent=1) + "\n", encoding="utf-8")
    warn = "".join(f"\n- {WARNINGS[w]}" for w in r["warnings"])
    print(f"Listed **{r['name']}** {r['version']} by {r['author']} ({r['id']}). It shows on the Mods page within the hour."
          + (f"\n\nIts card will say:{warn}" if warn else ""))


# --------------------------------------------------------------------------- selftest

def selftest():
    def pkg(files):
        b = io.BytesIO()
        with zipfile.ZipFile(b, "w") as z:
            for n, d in files.items():
                z.writestr(n, d)
        return b.getvalue()

    good = 'id = "torchic-buff"\nname = "T"\nauthor = "a"\nversion = "1"\ngame = "both"\ntype = ["data", "code"]\n'
    man, files = read_package(pkg({"torchic-buff/mod.toml": good, "torchic-buff/data/p.toml": "",
                                   "torchic-buff/code/c.toml": "", "torchic-buff/code/hook.bin": "x"}))
    assert man["id"] == "torchic-buff" and "data/p.toml" in files
    w = warnings_for(man, files, {"license": None, "created_at": "2020-01-01T00:00:00Z"},
                     {"created_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")})
    assert w == ["patches_code", "custom_code", "no_license", "new_repo"], w
    for files, why in [
        ({"x.txt": ""}, "no mod.toml"),
        ({"a/mod.toml": good, "b/mod.toml": good}, "more than one"),
        ({"mod.toml": good + "license = 'MIT'\n"}, "unknown key"),
        ({"mod.toml": good.replace('"torchic-buff"', '"Torchic"')}, "lowercase"),
        ({"mod.toml": good.replace('type = ["data", "code"]', 'type = "data"'), "code/c.toml": ""}, "code/ is in the zip"),
        ({"mod.toml": good, "../evil": ""}, "unsafe path"),
    ]:
        try:
            read_package(pkg(files))
            raise AssertionError(f"accepted: {why}")
        except ValueError as e:
            assert why in str(e), (why, str(e))
    body = ("### Repository\n\nhttps://github.com/someone/mod\n\n### Asset pattern (optional)\n\n_No response_\n\n"
            "### Checks\n\n- [X] one\n- [x] two\n- [x] three")
    f = form_fields(body)
    assert f["repository"] == "https://github.com/someone/mod" and f["checks"].count("[x]") == 2
    print("hub selftest: ok")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "resolve":
        resolve()
    elif cmd == "submit" and len(sys.argv) == 3:
        submit(sys.argv[2])
    elif cmd == "selftest":
        selftest()
    else:
        print(__doc__)
        sys.exit(2)
