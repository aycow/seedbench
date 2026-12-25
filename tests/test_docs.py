"""The public ZIP is authoritative, including documents outside docs/."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest
import zipfile

from scripts import check_docs


class LinkTests(unittest.TestCase):
    def check(self, entries):
        # The test root contains no documentation from the local checkout.
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "source.zip"
            with zipfile.ZipFile(path, "w") as archive:
                for page in check_docs.PAGES:
                    archive.writestr(page, "# Getting started\n")
                for subdir in check_docs.GUIDES:
                    archive.writestr(f"docs/{subdir}/guide.md", "# A guide\n")
                for name, content in entries.items():
                    archive.writestr(name, content)
            with contextlib.redirect_stdout(io.StringIO()):
                return check_docs.check_links(path)

    def test_images_fragments_and_case(self):
        page = "extras/a.md"
        entries = {page: "# Test\n[Read](../README.md#getting-started) ![alt](a%20b.png) [Up](#test)\n",
                   "extras/a b.png": "fixture"}
        self.assertEqual(self.check(entries), [])
        entries[page] += "[Case](../readme.md) ![Missing](a.png) [Bad](#missing) [Outside](../../README.md)\n"
        self.assertEqual(len(self.check(entries)), 4)

    def test_read_every_page_and_exclude_code_blocks(self):
        errors = self.check({"notes/internals.md": "~~~\n[x](absent.md)\n~~~\n[id]: ../missing.md\n"})
        self.assertEqual(errors, ["notes/internals.md -> ../missing.md"])

    def test_embedded_image_path_case(self):
        self.assertEqual(self.check({"extras/demo.md": '<img src="a.png">', "extras/a.png": "image"}), [])
        self.assertEqual(self.check({"extras/demo.md": '<img src="A.png">', "extras/a.png": "image"}),
                         ["extras/demo.md -> A.png"])

    def test_case_colliding_names(self):
        self.assertIn("case-colliding", self.check({"readme.md": "second"})[0])
