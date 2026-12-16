"""Build the installable module from an explicit list of runtime files."""

import hashlib
import re
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FILES = ("module.prop", "customize.sh", "boot-completed.sh", "power.sh", "action.sh")


def build():
    payload = {}
    for name in FILES:
        data = (ROOT / "module" / name).read_bytes()
        if b"\r" in data or not data.endswith(b"\n") or data.startswith(b"\xef\xbb\xbf"):
            raise ValueError(f"{name} must be LF-terminated without a BOM")
        payload[name] = data

    props = dict(line.split("=", 1) for line in payload["module.prop"].decode().splitlines())
    if props["id"] != "k60e_hotspot_saver" or not props["versionCode"].isdecimal():
        raise ValueError("Invalid module ID or versionCode")
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", props["version"]):
        raise ValueError("Use vMAJOR.MINOR.PATCH for version")

    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    archive = dist / f"{props['id']}-{props['version']}.zip"
    with zipfile.ZipFile(archive, "w") as package:
        for name, data in payload.items():
            info = zipfile.ZipInfo(name)  # Fixed timestamp for reproducible builds.
            info.create_system = 3
            info.external_attr = (0o100755 if name.endswith(".sh") else 0o100644) << 16
            package.writestr(info, data)

    with zipfile.ZipFile(archive) as package:
        if package.namelist() != list(FILES) or package.testzip() is not None:
            raise ValueError("Invalid ZIP contents")
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_suffix(".zip.sha256").write_bytes(f"{digest}  {archive.name}\n".encode())
    print(f"{digest}  {archive}")


if __name__ == "__main__":
    build()
