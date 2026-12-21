"""Regenerate the embedded file icons from the pinned Material Icon Theme package."""
import gzip
import hashlib
import io
import json
from pathlib import Path
import tarfile
import urllib.request

assets = Path(__file__).resolve().parents[1] / "crates/app/assets"
url = "https://registry.npmjs.org/material-icon-theme/-/material-icon-theme-5.41.0.tgz"
data = urllib.request.urlopen(url, timeout=60).read()
if hashlib.sha256(data).hexdigest() != "4cea1bd14637a465c01c1dcc11ffdf2b953de73e30d5e3215c3e828e0218bf6f":
    raise ValueError("Material Icon Theme digest mismatch")
with tarfile.open(fileobj=io.BytesIO(data)) as archive:
    manifest = json.load(archive.extractfile("package/dist/material-icons.json"))
    pack = {key: manifest[key] for key in ["fileExtensions", "fileNames", "folderNames"]}
    keys = {"file", "folder"}.union(*(values.values() for values in pack.values()))
    icons = {}
    for key in sorted(keys):
        name = Path(manifest["iconDefinitions"][key]["iconPath"]).name
        icons[key] = archive.extractfile("package/icons/" + name).read().decode()
    pack["icons"] = icons
    (assets / "file-icons.json.gz").write_bytes(gzip.compress(json.dumps(pack, sort_keys=True).encode(), mtime=0))
    (assets / "file-icons-LICENSE.txt").write_bytes(archive.extractfile("package/LICENSE").read())
    print(len(icons), "icons")
