"""Writes the topic icons (Lucide) into the asset catalog, from the same gpui-kit-assets version the PC app uses.

The crate's checksum comes from Cargo.lock. Run from anywhere: python3 ios/scripts/topic-icons.py [downloaded .crate]
"""
import hashlib, io, json, pathlib, re, shutil, sys, tarfile, urllib.request

ICONS = """folder inbox users user-round building-2 rocket house briefcase calendar book-open lightbulb heart star
flag target wallet receipt shopping-cart plane car bike map-pin camera music palette code server database smartphone
wrench flask-conical graduation-cap megaphone message-circle mail phone leaf dumbbell utensils gift""".split()

NUMBER, FLAG = r"[\s,]*([-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?)", r"[\s,]*([01])"
ARC = re.compile(NUMBER * 3 + FLAG * 2 + NUMBER * 2)


def spaced_arcs(svg):
    """Xcode misreads arc flags written without separators ("0 0010-10"), so write every arc out."""
    return re.sub(r"([aA])([^a-zA-Z\"]+)", lambda m: m[1] + ARC.sub(lambda a: " ".join(a.groups()) + " ", m[2]).strip()
                  if ARC.match(m[2]) else m[0], svg)


ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "ios/Mindpalace/Resources/Assets.xcassets/Topic"
INFO = {"author": "xcode", "version": 1}

lock = (ROOT / "Cargo.lock").read_text()
version, checksum = re.search(r'name = "gpui-kit-assets"\nversion = "(.+?)"\n(?:.*\n)*?checksum = "(.+?)"', lock).groups()
if len(sys.argv) > 1:
    raw = pathlib.Path(sys.argv[1]).read_bytes()
else:
    raw = urllib.request.urlopen(f"https://static.crates.io/crates/gpui-kit-assets/gpui-kit-assets-{version}.crate").read()
if hashlib.sha256(raw).hexdigest() != checksum:
    sys.exit("checksum differs from Cargo.lock")

shutil.rmtree(OUT, ignore_errors=True)
OUT.mkdir(parents=True)
(OUT / "Contents.json").write_text(json.dumps({"info": INFO, "properties": {"provides-namespace": True}}, indent=2) + "\n")
with tarfile.open(fileobj=io.BytesIO(raw)) as tar:
    base = f"gpui-kit-assets-{version}"
    read = lambda name: tar.extractfile(f"{base}/{name}").read().decode()
    for name in ICONS:
        d = OUT / f"{name}.imageset"
        d.mkdir()
        (d / f"{name}.svg").write_text(spaced_arcs(read(f"assets/icons/{name}.svg")).replace("currentColor", "#000"))
        (d / "Contents.json").write_text(json.dumps({
            "images": [{"filename": f"{name}.svg", "idiom": "universal"}],
            "info": INFO,
            "properties": {"preserves-vector-representation": True, "template-rendering-intent": "template"},
        }, indent=2) + "\n")
    (ROOT / "ios/Mindpalace/Resources/LICENSE-LUCIDE.txt").write_text(read("LICENSE-LUCIDE"))
swift = ",\n".join("    " + ", ".join(f'"{n}"' for n in ICONS[i:i + 6]) for i in range(0, len(ICONS), 6))
(ROOT / "ios/Mindpalace/Design/TopicIconNames.swift").write_text(
    f"// Written by ios/scripts/topic-icons.py.\nlet topicIconNames: [String] = [\n{swift},\n]\n")
print(len(ICONS), "icons")
