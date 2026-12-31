"""Publishing must fail closed if any approved byte or release detail changes."""
from hashlib import sha256
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import release


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.tag = "v1.2.0"
        self.files = {name: name.encode() for name in release.packages(self.tag)}
        manifest = "".join(f"{sha256(data).hexdigest()}  {name}\r\n"
                           for name, data in self.files.items()).encode()
        self.files[release.MANIFEST] = manifest
        self.digest = sha256(manifest).hexdigest()

    def test_exact_windows_manifest(self):
        self.assertEqual(release.verify(self.tag, self.files), self.digest)

    def test_both_native_artifacts_must_be_complete(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            for arch in release.ARCHES:
                source = root / arch
                source.mkdir()
                entries = []
                for name in release.packages(self.tag, (arch,)):
                    data = self.files[name]
                    (source / name).write_bytes(data)
                    entries.append(f"{sha256(data).hexdigest()}  {name}\r\n")
                (source / release.MANIFEST).write_bytes("".join(entries).encode("ascii"))
            self.assertEqual(release.assemble(self.tag, root), self.files)
            for arch in release.ARCHES:
                name = release.packages(self.tag, (arch,))[1]
                (root / arch / name).unlink()
                with self.assertRaises(ValueError):
                    release.assemble(self.tag, root)
                (root / arch / name).write_bytes(self.files[name])

    def test_missing_extra_and_changed_files(self):
        for files in [dict(self.files, extra=b"test"), {},
                      {**self.files, release.packages(self.tag)[0]: b"changed"},
                      {**self.files, release.MANIFEST: b"bad\n"}]:
            with self.assertRaises(ValueError):
                release.verify(self.tag, files)
        with self.assertRaises(ValueError):
            release.verify(self.tag, self.files, "0" * 64)

    @patch.dict("os.environ", GITHUB_REPOSITORY="example/repo")
    @patch("release.subprocess.run")
    @patch("release.subprocess.check_output")
    def test_only_a_verified_draft_is_published(self, read, write):
        draft = dict(id=42, tag_name=self.tag, draft=True, prerelease=False,
                     name="Title", body="Text", assets=[
                         dict(id=i, name=name, state="uploaded") for i, name in enumerate(self.files)
                     ])
        for invalid in [{"draft": False}, {"prerelease": True}, {"name": "changed"},
                        {"body": "changed"}, {"assets": []}]:
            read.side_effect = [json.dumps([{**draft, **invalid}])]
            with self.assertRaises(ValueError):
                release.publish(self.tag, "Title", "Text", self.digest)
        read.side_effect = [json.dumps([draft]), *self.files.values()]
        with self.assertRaises(ValueError):
            release.publish(self.tag, "Title", "Text", "unapproved")
        write.assert_not_called()
        read.side_effect = [json.dumps([draft]), *self.files.values()]
        release.publish(self.tag, "Title", "Text", self.digest)
        write.assert_called_once()
        self.assertIn("repos/example/repo/releases/42", write.call_args.args[0])
        self.assertIn("draft=false", write.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
