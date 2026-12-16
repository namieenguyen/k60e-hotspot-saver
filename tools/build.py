"""Build the installable module from an explicit list of runtime files."""

import hashlib
import os
import re
import struct
import subprocess
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FILES = ("module.prop", "customize.sh", "boot-completed.sh", "action.sh")
TARGET = "aarch64-unknown-linux-musl"
BINARY = "hotspot-saver"


def properties(text):
    return dict(line.split("=", 1) for line in text.splitlines() if line and not line.startswith("#"))


def release_tag(props, ref, previous):
    version = props["version"]
    if ref.startswith("refs/tags/"):
        if ref != f"refs/tags/{version}":
            raise ValueError(f"Tag must match module version {version}")
        return version
    if ref != "refs/heads/main" or not previous or previous["version"] == version:
        return ""

    def numbers(tag):
        return tuple(map(int, tag.removeprefix("v").split(".")))

    if numbers(version) <= numbers(previous["version"]):
        return ""
    if int(props["versionCode"]) <= int(previous["versionCode"]):
        raise ValueError("Increase versionCode for a new release")
    return version


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def publish_outputs(props, archive):
    output = os.environ.get("GITHUB_OUTPUT")
    if not output:
        return
    tag = ""
    if os.environ.get("GITHUB_EVENT_NAME") == "push":
        ref = os.environ["GITHUB_REF"]
        before = os.environ.get("PUSH_BEFORE", "")
        previous = None
        if ref == "refs/heads/main" and before and before != "0" * 40:
            previous = properties(git("show", f"{before}:module/module.prop"))
        tag = release_tag(props, ref, previous)
    with open(output, "a", encoding="utf-8") as stream:
        print(f"archive={archive.name}", file=stream)
        print(f"tag={tag}", file=stream)


def build_binary():
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "--target", TARGET,
         "--target-dir", "target", "--bin", BINARY],
        cwd=ROOT, check=True,
    )
    data = (ROOT / "target" / TARGET / "release" / BINARY).read_bytes()
    # Require a little-endian ARM64 ELF without a dynamic interpreter.
    if data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\xb7\x00":
        raise ValueError("Expected an ARM64 executable")
    offset = struct.unpack_from("<Q", data, 32)[0]
    size, count = struct.unpack_from("<HH", data, 54)
    if not count or any(
        struct.unpack_from("<I", data, offset + i * size)[0] == 3 for i in range(count)
    ):
        raise ValueError("Expected a standalone executable")
    return data


def build():
    payload = {}
    for name in FILES:
        data = (ROOT / "module" / name).read_bytes()
        if b"\r" in data or not data.endswith(b"\n") or data.startswith(b"\xef\xbb\xbf"):
            raise ValueError(f"{name} must be LF-terminated without a BOM")
        payload[name] = data

    props = properties(payload["module.prop"].decode())
    if props["id"] != "k60e_hotspot_saver" or not props["versionCode"].isdecimal():
        raise ValueError("Invalid module ID or versionCode")
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", props["version"]):
        raise ValueError("Use vMAJOR.MINOR.PATCH for version")
    payload[BINARY] = build_binary()

    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    commit = git("rev-parse", "HEAD")[:7]
    archive = dist / f"{props['id']}-{props['version'].removeprefix('v')}-{commit}.zip"
    with zipfile.ZipFile(archive, "w") as package:
        for name, data in payload.items():
            info = zipfile.ZipInfo(name)  # Fixed timestamp for reproducible builds.
            info.create_system = 3
            info.external_attr = (0o100644 if name == "module.prop" else 0o100755) << 16
            package.writestr(info, data)

    with zipfile.ZipFile(archive) as package:
        if package.namelist() != list(payload) or package.testzip() is not None:
            raise ValueError("Invalid ZIP contents")
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_suffix(".zip.sha256").write_bytes(f"{digest}  {archive.name}\n".encode())
    publish_outputs(props, archive)
    print(f"{digest}  {archive}")


if __name__ == "__main__":
    build()
