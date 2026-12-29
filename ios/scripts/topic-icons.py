"""Writes all topic icons (Lucide) into one resource, from the same gpui-kit-assets version the PC app uses.

Each line: name, a tab, and the outline as absolute M, L, C and Z commands on a 24 × 24 field, so that the app only
needs a tiny reader. The crate's checksum comes from Cargo.lock. Run from anywhere:
python3 ios/scripts/topic-icons.py [downloaded .crate]
"""
import hashlib, io, json, math, pathlib, re, sys, tarfile, urllib.request, xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parents[2]
K = 0.5522847498


def arc(x1, y1, rx, ry, turn, large, sweep, x2, y2):
    """SVG arc to cubic curves (SVG 1.1, F.6)."""
    if (x1, y1) == (x2, y2):
        return []
    if not rx or not ry:
        return [("L", x2, y2)]
    rx, ry, phi = abs(rx), abs(ry), math.radians(turn)
    c, s = math.cos(phi), math.sin(phi)
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    px, py = c * dx + s * dy, -s * dx + c * dy
    size = (px / rx) ** 2 + (py / ry) ** 2
    if size > 1:
        rx, ry = rx * math.sqrt(size), ry * math.sqrt(size)
    a = (rx * py) ** 2 + (ry * px) ** 2
    f = math.sqrt(max(0, ((rx * ry) ** 2 - a) / a)) * (-1 if large == sweep else 1)
    qx, qy = f * rx * py / ry, -f * ry * px / rx
    cx, cy = c * qx - s * qy + (x1 + x2) / 2, s * qx + c * qy + (y1 + y2) / 2
    start = math.atan2((py - qy) / ry, (px - qx) / rx)
    delta = math.atan2((-py - qy) / ry, (-px - qx) / rx) - start
    if sweep and delta < 0:
        delta += 2 * math.pi
    if not sweep and delta > 0:
        delta -= 2 * math.pi
    n = max(1, math.ceil(abs(delta) / (math.pi / 2) - 1e-6))
    t = 4 / 3 * math.tan(delta / n / 4)
    at = lambda x, y: (c * rx * x - s * ry * y + cx, s * rx * x + c * ry * y + cy)
    out = []
    for i in range(n):
        a, b = start + delta * i / n, start + delta * (i + 1) / n
        out.append(("C", *at(math.cos(a) - t * math.sin(a), math.sin(a) + t * math.cos(a)),
                    *at(math.cos(b) + t * math.sin(b), math.sin(b) - t * math.cos(b)), *at(math.cos(b), math.sin(b))))
    return out


def path(d):
    """Arc flags may stand without separators ("0 0010-10"), so the reader takes them one digit at a time."""
    pos, cmd, out = 0, None, []
    x = y = sx = sy = 0.0
    last = None

    def skip():
        nonlocal pos
        while pos < len(d) and d[pos] in " ,\n\t":
            pos += 1

    def num():
        nonlocal pos
        skip()
        m = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?").match(d, pos)
        pos = m.end()
        return float(m[0])

    def flag():
        nonlocal pos
        skip()
        pos += 1
        return d[pos - 1] == "1"

    while True:
        skip()
        if pos >= len(d):
            return out
        if d[pos].isalpha():
            cmd, pos = d[pos], pos + 1
        up, rel = cmd.upper(), cmd.islower()
        ox, oy = (x, y) if rel else (0, 0)
        if up == "Z":
            out.append(("Z",))
            x, y, last = sx, sy, None
            continue
        if up == "M":
            x, y = ox + num(), oy + num()
            sx, sy = x, y
            out.append(("M", x, y))
            cmd = "l" if rel else "L"
        elif up in "LHV":
            nx = ox + num() if up != "V" else x
            ny = oy + num() if up != "H" else y
            x, y = nx, ny
            out.append(("L", x, y))
        elif up in "CS":
            if up == "C":
                a = (ox + num(), oy + num())
            else:
                a = (2 * x - last[1], 2 * y - last[2]) if last and last[0] == "C" else (x, y)
            b = (ox + num(), oy + num())
            x, y = ox + num(), oy + num()
            out.append(("C", *a, *b, x, y))
            last = ("C", *b)
            continue
        elif up in "QT":
            if up == "Q":
                q = (ox + num(), oy + num())
            else:
                q = (2 * x - last[1], 2 * y - last[2]) if last and last[0] == "Q" else (x, y)
            nx, ny = ox + num(), oy + num()
            out.append(("C", x + 2 / 3 * (q[0] - x), y + 2 / 3 * (q[1] - y), nx + 2 / 3 * (q[0] - nx), ny + 2 / 3 * (q[1] - ny), nx, ny))
            x, y, last = nx, ny, ("Q", *q)
            continue
        elif up == "A":
            rx, ry, turn, large, sweep = num(), num(), num(), flag(), flag()
            nx, ny = ox + num(), oy + num()
            out += arc(x, y, rx, ry, turn, large, sweep, nx, ny)
            x, y = nx, ny
        else:
            sys.exit(f"unknown command {cmd} in {d}")
        last = None


def ellipse(cx, cy, rx, ry):
    a, b = rx * K, ry * K
    return [("M", cx + rx, cy), ("C", cx + rx, cy + b, cx + a, cy + ry, cx, cy + ry), ("C", cx - a, cy + ry, cx - rx, cy + b, cx - rx, cy),
            ("C", cx - rx, cy - b, cx - a, cy - ry, cx, cy - ry), ("C", cx + a, cy - ry, cx + rx, cy - b, cx + rx, cy), ("Z",)]


def outline(svg):
    out = []
    for e in ET.fromstring(svg).iter():
        tag, v = e.tag.split("}")[-1], lambda k, default=0.0: float(e.get(k, default))
        if tag == "svg":
            continue
        if tag == "path":
            out += path(e.get("d"))
        elif tag == "circle":
            out += ellipse(v("cx"), v("cy"), v("r"), v("r"))
        elif tag == "ellipse":
            out += ellipse(v("cx"), v("cy"), v("rx"), v("ry"))
        elif tag == "line":
            out += [("M", v("x1"), v("y1")), ("L", v("x2"), v("y2"))]
        elif tag in ("polyline", "polygon"):
            out += path("M" + e.get("points") + ("Z" if tag == "polygon" else ""))
        elif tag == "rect":
            x, y, w, h = v("x"), v("y"), v("width"), v("height")
            r = min(float(e.get("rx", e.get("ry", 0))), w / 2, h / 2)
            out += path(f"M{x + r} {y}H{x + w - r}A{r} {r} 0 0 1 {x + w} {y + r}V{y + h - r}A{r} {r} 0 0 1 {x + w - r} {y + h}"
                        f"H{x + r}A{r} {r} 0 0 1 {x} {y + h - r}V{y + r}A{r} {r} 0 0 1 {x + r} {y}Z")
        else:
            sys.exit(f"unknown element {tag}")
    return "".join(c[0] + " ".join(f"{n:.2f}".rstrip("0").rstrip(".") for n in c[1:]) for c in out)


lock = (ROOT / "Cargo.lock").read_text()
version, checksum = re.search(r'name = "gpui-kit-assets"\nversion = "(.+?)"\n(?:.*\n)*?checksum = "(.+?)"', lock).groups()
if len(sys.argv) > 1:
    raw = pathlib.Path(sys.argv[1]).read_bytes()
else:
    raw = urllib.request.urlopen(f"https://static.crates.io/crates/gpui-kit-assets/gpui-kit-assets-{version}.crate").read()
if hashlib.sha256(raw).hexdigest() != checksum:
    sys.exit("checksum differs from Cargo.lock")
names = json.loads((ROOT / "crates/palace/src/lucide_tags.json").read_text())
lines = []
with tarfile.open(fileobj=io.BytesIO(raw)) as tar:
    base = f"gpui-kit-assets-{version}"
    for m in tar.getmembers():
        if (found := re.fullmatch(rf"{re.escape(base)}/assets/icons/([a-z0-9-]+)\.svg", m.name)) and found[1] in names:
            lines.append(f"{found[1]}\t{outline(tar.extractfile(m).read())}\n")
    (ROOT / "ios/Mindpalace/Resources/LICENSE-LUCIDE.txt").write_bytes(tar.extractfile(f"{base}/LICENSE-LUCIDE").read())
(ROOT / "ios/Mindpalace/Resources/topic-icons.txt").write_text("".join(sorted(lines)))
print(len(lines), "icons")
