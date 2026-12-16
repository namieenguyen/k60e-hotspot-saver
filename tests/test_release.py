import hashlib
import os
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

from tools import build


class ReleaseTests(unittest.TestCase):
    previous = {"version": "v1.0.0", "versionCode": "10000"}
    current = {"version": "v1.1.0", "versionCode": "10100"}

    def test_only_new_main_versions_trigger_automatic_releases(self):
        main = "refs/heads/main"
        self.assertEqual(build.release_tag(self.current, main, self.previous), "v1.1.0")
        self.assertEqual(build.release_tag(self.current, main, self.current), "")
        self.assertEqual(build.release_tag(self.previous, main, self.current), "")
        self.assertEqual(build.release_tag(self.current, "refs/heads/dev", self.previous), "")
        self.assertEqual(build.release_tag(self.current, main, None), "")
        patch = {"version": "v1.10.0", "versionCode": "11000"}
        self.assertEqual(build.release_tag(patch, main, self.current), "v1.10.0")
        with self.assertRaisesRegex(ValueError, "versionCode"):
            build.release_tag(dict(self.current, versionCode="10000"), main, self.previous)

    def test_manual_tag_must_match(self):
        self.assertEqual(build.release_tag(self.current, "refs/tags/v1.1.0", None), "v1.1.0")
        with self.assertRaisesRegex(ValueError, "Tag must match"):
            build.release_tag(self.current, "refs/tags/v1.0.0", None)

    def test_package_name_checksum_and_workflow_outputs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            module = root / "module"
            module.mkdir()
            for name in build.FILES:
                (module / name).write_bytes(b"#!/system/bin/sh\n")
            (module / "module.prop").write_bytes(
                b"id=k60e_hotspot_saver\nversion=v1.1.0\nversionCode=10100\n"
            )
            output = root / "outputs"
            env = {
                "GITHUB_OUTPUT": str(output),
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_REF": "refs/heads/main",
                "PUSH_BEFORE": "a" * 40,
            }
            history = ["f50f762" + "b" * 33, "version=v1.0.0\nversionCode=10000"]
            with patch.object(build, "ROOT", root), patch.dict(os.environ, env), \
                    patch.object(build, "build_binary", return_value=b"fixture"), \
                    patch.object(build, "git", side_effect=history) as git:
                build.build()
                git.assert_called_with("show", f"{env['PUSH_BEFORE']}:module/module.prop")

            archive = root / "dist/k60e_hotspot_saver-1.1.0-f50f762.zip"
            self.assertEqual(output.read_text().splitlines(), [f"archive={archive.name}", "tag=v1.1.0"])
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            self.assertEqual(archive.with_suffix(".zip.sha256").read_text(), f"{digest}  {archive.name}\n")
            with zipfile.ZipFile(archive) as package:
                self.assertEqual(package.namelist(), [*build.FILES, build.BINARY])
            for event in ["pull_request", "workflow_dispatch"]:
                output.write_text("")
                with patch.dict(os.environ, dict(env, GITHUB_EVENT_NAME=event)):
                    build.publish_outputs(self.current, archive)
                self.assertEqual(output.read_text().splitlines()[-1], "tag=")
