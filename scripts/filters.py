#!/usr/bin/env python3
"""Prepares the block lists AERO ships, in assets/filters.

    python3 -I scripts/filters.py <folder>

<folder> holds the lists as their authors publish them; a missing one is downloaded there first.
uBlock's `!#include` and `!#if` lines are resolved for a Chromium browser, `domain=site.*` is written
out, and rules AERO cannot apply (page scripts, HTML filters) are left out. Nothing else is changed.
"""
import base64, pathlib, re, sys, urllib.request

UBLOCK = "https://ublockorigin.github.io/uAssets/filters/"
EASY = "https://easylist.to/easylist/"
LISTS = {
    "easylist.list": [EASY + "easylist.txt"],
    "easyprivacy.list": [EASY + "easyprivacy.txt"],
    "ublock.list": [UBLOCK + n for n in ("filters.txt", "privacy.txt", "unbreak.txt", "quick-fixes.txt")],
    "danger.list": [UBLOCK + "badware.txt"],
    "liste-fr.list": ["https://easylist-downloads.adblockplus.org/liste_fr.txt"],
}
# Harmless stand-ins for blocked scripts that pages wait for.
BLOCKER = "https://raw.githubusercontent.com/gorhill/uBlock/1.78.2/src/"
# The engine reads `domain=site.*` as a plain name: such rules are written out for these endings.
ENDINGS = """com net org info io co me tv fr de es it nl be ch at eu pl pt se no dk fi ie cz sk hu ro bg gr ru ua
tr lu uk co.uk ca us mx com.mx com.br com.ar com.au co.nz co.jp jp co.kr co.in in co.za com.tr""".split()
TRUE = {"ext_ublock", "env_chromium", "cap_user_stylesheet", "adguard_ext_chromium"}


def read(folder, url):
    path = folder / url.rsplit("/", 1)[1]
    if not path.exists():
        with urllib.request.urlopen(url, timeout=60) as answer:
            path.write_bytes(answer.read())
    return path.read_text("utf-8", "replace")


def true(test):
    test = test.strip()
    if "||" in test:
        return any(map(true, test.split("||")))
    if "&&" in test:
        return all(map(true, test.split("&&")))
    return not true(test[1:]) if test.startswith("!") else test.strip("() ") in TRUE


def rules(folder, url, seen):
    kept = []
    for line in read(folder, url).splitlines():
        line = line.strip()
        if line.startswith("!#if"):
            kept.append(true(line[4:]))
        elif line.startswith("!#else"):
            kept[-1] = not kept[-1]
        elif line.startswith("!#endif"):
            kept.pop()
        elif not all(kept):
            continue
        elif line.startswith("!#include"):
            name = line.split()[1]
            assert "/" not in name and "\\" not in name, name
            if name not in seen:
                seen.add(name)
                yield from rules(folder, UBLOCK + name, seen)
        elif line and line[0] not in "![" and "#+js(" not in line and "##^" not in line:
            yield line
    assert not kept, url


def spelled(rule):
    """The rule with each `site.*` of its `domain=` option written out."""
    def names(option):
        found = []
        for name in option[2].split("|"):
            found += [name[:-1] + end for end in ENDINGS] if name.endswith(".*") else [name]
        return option[1] + "|".join(found)
    if ".*" not in rule or "##" in rule or "#@#" in rule or "#?#" in rule:
        return rule
    return re.sub(r"((?:[$,])(?:domain|from)=)([^,]+)", names, rule)


def neutral(folder, used):
    """`name[,alias]<tab>base64` for each stand-in a rule asks for."""
    table = read(folder, BLOCKER + "js/redirect-resources.js").split("new Map([", 1)[1]
    for name, body in re.findall(r"\[ *'([^']+)', *\{(.*?)\} *\]", table, re.S):
        aliases = re.search(r"alias: *(\[.*?\]|'[^']*')", body, re.S)
        names = [name] + (re.findall(r"'([^']*)'", aliases[1]) if aliases else [])
        if used.isdisjoint(names):
            continue
        read(folder, BLOCKER + "web_accessible_resources/" + name)
        yield ",".join(names) + "\t" + base64.b64encode((folder / name).read_bytes()).decode()


def main():
    folder = pathlib.Path(sys.argv[1])
    out = pathlib.Path(__file__).resolve().parent.parent / "assets/filters"
    out.mkdir(exist_ok=True)
    used = set()
    for name, urls in LISTS.items():
        found = list(dict.fromkeys(spelled(rule) for url in urls for rule in rules(folder, url, set())))
        old = out / name
        # An empty or gutted list means a failed download or a new format, not a quieter web.
        if old.exists() and len(found) < 0.8 * sum(1 for l in old.open(encoding="utf-8") if l[0] != "!"):
            sys.exit(f"{name}: only {len(found)} rules, kept the previous list")
        head = [f"! {url}" for url in urls] + ["! Licence and authors: see README.md"]
        old.write_bytes(("\n".join(head + found) + "\n").encode())
        print(f"{len(found):7} rules  {old.stat().st_size / 1e6:.2f} MB  {name}")
        used.update(re.findall(r"redirect(?:-rule)?=([^,:]+)", "\n".join(found)))
    stand_ins = list(neutral(folder, used))
    (out / "neutral.list").write_text("\n".join(stand_ins) + "\n", "utf-8")
    print(f"{len(stand_ins):7} files  neutral.list")


main()
