"""Écrit THIRD_PARTY.md : les licences de tout ce qu'AERO livre et que d'autres ont fait.

À relancer quand Cargo.lock change : python3 -I scripts/licences.py
Chromium et ses bibliothèques ont déjà les leurs dans CREDITS.html, livré à côté.
"""

import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = "aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc"

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""

CEF = """Copyright (c) 2008-2020 Marshall A. Greenblatt. Portions Copyright (c) 2006-2009 Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

   * Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.
   * Neither the name of Google Inc. nor the name Chromium Embedded Framework nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""

HEAD = """# Third-party notices

AERO is free software under the GNU General Public License v3.0: see `LICENSE`. It contains the work of others, listed here with their licences. Chromium and the libraries it is made of are listed in `CREDITS.html`, next to AERO once installed. This file is written by `scripts/licences.py`.

## Data

| What | From | Licence |
| --- | --- | --- |
| Block lists | EasyList, EasyPrivacy, Liste FR, uBlock Origin | See [`filters/README.md`](assets/filters/README.md) |
| Weather | [Open-Meteo.com](https://open-meteo.com/) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| City names | [GeoNames](https://www.geonames.org), through Open-Meteo | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| Windows time zone names (`src/app/zones.txt`) | [Unicode CLDR](https://cldr.unicode.org), `windowsZones` | Unicode License v3, below |
| Public Suffix List, inside `psl` | [publicsuffix.org](https://publicsuffix.org) | [MPL-2.0](https://mozilla.org/MPL/2.0/) |
"""


def crates():
    """Les bibliothèques liées à AERO, sans celles qui ne servent qu'à le compiler."""
    names = set()
    for target in TARGETS:
        tree = subprocess.run(
            ["cargo", "tree", "--locked", "--target", target, "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout
        names |= {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    meta = json.loads(subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout)
    linked = [p for p in meta["packages"] if p["name"] != "aero" and (p["name"], "v" + p["version"]) in names]
    return sorted(linked, key=lambda p: (p["name"], p["version"]))


def notice(package):
    """Le texte choisi : MIT si l'auteur le propose, sinon le sien. Et à qui il est."""
    folder = Path(package["manifest_path"]).parent
    texts = [f.read_text(encoding="utf-8") for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith("licen")]
    text = next((t for t in texts if "Permission is hereby granted" in t and "MIT" in package["license"]), None)
    text = text or next(iter(texts), None)
    if text is None and "MIT" in package["license"]:
        text = MIT
    assert text or package["license"] == "Apache-2.0", f"{package['name']} : aucun texte de licence"
    whose = re.findall(r"^\s*(Copyright (?:\(c\)|©|\d).*?)\s*$", text or "", re.M | re.I)
    if text and "Permission is hereby granted" in text and "UNICODE" not in text:
        text = MIT  # même texte, à la mise en page près : `whose` garde ce qui change
    return text, whose or [f"By {', '.join(a.split(' <')[0] for a in package['authors']) or 'its authors'}"]


def main():
    out, groups, apache = [HEAD], {}, None
    for package in crates():
        text, whose = notice(package)
        if text is None:
            folder = Path(package["manifest_path"]).parent.parent
            text = apache = apache or next(iter(sorted(folder.glob("serde-1*/LICENSE-APACHE")))).read_text(encoding="utf-8")
        groups.setdefault(" ".join(text.split()), (text, []))[1].append((package, whose))
    mit = groups.setdefault(" ".join(MIT.split()), (MIT, []))[1]
    noise = {"name": "webgl-noise", "version": "", "license": "MIT", "repository": "https://github.com/ashima/webgl-noise"}
    mit.append((noise, ["Copyright (C) 2011 by Ashima Arts", "Copyright (C) 2011-2016 by Stefan Gustavson"]))

    lucide = (ROOT / "assets/icons/LUCIDE_LICENSE.txt").read_text(encoding="utf-8").strip()
    out.append(f"## Chromium Embedded Framework\n\n<https://github.com/chromiumembedded/cef>\n\n```\n{CEF}\n```\n")
    out.append(f"## Lucide icons\n\n<https://lucide.dev>\n\n```\n{lucide}\n```\n")
    out.append("## Libraries\n\nUsed as published, without change. The source of each is at the address given.\n")
    for text, members in sorted(groups.values(), key=lambda g: -len(g[1])):
        for package, whose in members:
            link = package["repository"] or f"https://crates.io/crates/{package['name']}"
            out.append(f"- **{package['name']}** {package['version']} (<{link}>), {package['license']}. {'; '.join(whose)}".replace("  ", " "))
        out.append(f"\n```\n{text.strip()}\n```\n")
    (ROOT / "THIRD_PARTY.md").write_text("\n".join(out), encoding="utf-8")
    print(sum(len(m) for _, m in groups.values()), "bibliothèques,", len(groups), "textes")


if __name__ == "__main__":
    main()
