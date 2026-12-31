#!/usr/bin/env python3
"""Collects the licences of all Rust libraries in the iPhone app into Mindpalace/Resources/LICENSES-RUST.txt.

Run it after the dependencies in Cargo.lock have changed: python3 ios/scripts/licenses.py
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "ios/Mindpalace/Resources/LICENSES-RUST.txt"
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")
MIT = "Permission is hereby granted, free of charge"
APACHE = "Apache License"
MPL = "Mozilla Public License"

MIT_TEXT = """MIT License

Copyright (c) {who}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def packages():
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "aarch64-apple-ios"], cwd=ROOT))
    by_id = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [i for i, p in by_id.items() if p["name"] == "mindpalace-mobile"]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((by_id[i] for i in seen if by_id[i]["source"]), key=lambda p: (p["name"], p["version"]))


def files(folder):
    return [f.read_text("utf-8", "replace").strip() for f in sorted(folder.iterdir())
            if f.is_file() and f.name.upper().startswith(NAMES)]


def shared_text(mark):
    """A licence whose wording is the same everywhere, from any library cargo has already downloaded."""
    for f in sorted((pathlib.Path.home() / ".cargo/registry/src").glob("*/*/LICENSE*")):
        if f.is_file():
            text = f.read_text("utf-8", "replace").strip()
            if text.startswith(mark) and len(text) > 9000:
                return text
    sys.exit(f"No text found for: {mark}")


def texts(p):
    found, licence = files(pathlib.Path(p["manifest_path"]).parent), p["license"] or ""
    if found:
        if " AND " in licence:
            return found
        # where there is a choice, the short one; notices always come along
        return [t for t in found if MIT in t][:1] or found
    if "Apache-2.0" in licence:
        return [shared_text(APACHE)]
    if licence == "MPL-2.0":
        return [shared_text(MPL)]
    if licence == "MIT":
        return [MIT_TEXT.format(who=", ".join(a.split(" <")[0] for a in p["authors"]) or f"the authors of {p['name']}")]
    sys.exit(f"{p['name']}: no licence text for {licence}")


def main():
    used = {}
    all_packages = packages()
    for p in all_packages:
        for text in texts(p):
            key = " ".join(text.split())
            used.setdefault(key, (text, []))[1].append(p)
    parts = [f"Mindpalace contains {len(all_packages)} open source libraries written in Rust. They come with the Rust standard library (MIT or Apache-2.0, The Rust Project contributors). Their licences follow, each with the libraries it applies to."]
    for text, owners in sorted(used.values(), key=lambda x: (-len(x[1]), x[1][0]["name"])):
        lines = [f"{p['name']} {p['version']}" + (f" (source: {p['repository']})" if p["license"] == "MPL-2.0" else "") for p in owners]
        parts.append("─" * 24 + "\n" + ", ".join(lines) + "\n\n" + "\n".join(l.rstrip() for l in text.splitlines()))
    OUT.write_text("\n\n".join(parts) + "\n", "utf-8")
    print(f"{len(all_packages)} libraries, {len(used)} texts, {OUT.stat().st_size // 1024} KB")


main()
