"""Exercise stable publication without credentials or network access."""
from importlib.util import spec_from_file_location, module_from_spec
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import unittest

spec = spec_from_file_location("downloads", Path(__file__).with_name("publish-downloads.py"))
downloads = module_from_spec(spec)
spec.loader.exec_module(downloads)
flatpak, portable, windows, mac = downloads.TYPES


def release(tag, *files, draft=False, prerelease=False):
    return dict(tag_name=tag, draft=draft, prerelease=prerelease,
                assets=[dict(name=name, state="uploaded", size=321) for name in files])


class StableDownloads(unittest.TestCase):
    def test_public_links_stay_on_stable_packages(self):
        root = Path(__file__).resolve().parents[1]
        links = {"https://dl.sevenpitch.dev/latest/" + name for name in downloads.TYPES}
        home = root / "landing"
        pages = [home / "index.html", *(home / lang / "index.html"
                                        for lang in ("es", "pt", "fr", "ja"))]
        for path in [root / "README.md", *(root / "docs/manual").glob("manual*.html"), *pages]:
            with self.subTest(path=path):
                source = path.read_text(encoding="utf-8")
                hrefs = re.findall(r'(?:href="|\]\()(https://[^")]+)', source)
                packages = {url for url in hrefs if url.endswith((".flatpak", ".zip", ".tar.xz"))}
                self.assertEqual(packages, links)
                if path in pages:
                    data = re.search(r'<script type="application/ld\+json">(.*?)</script>',
                                     source, re.S)
                    software = next(item for item in json.loads(data[1])["@graph"]
                                    if "downloadUrl" in item)
                    self.assertEqual(set(software["downloadUrl"]), links)
                    self.assertIn("flatpak install --user " + flatpak, source)
                    self.assertNotRegex(source, r"jap-studio-\d+\.\d+\.\d+-x86_64\.flatpak")

    def test_partial_release_and_out_of_order_rebuild(self):
        releases = [
            release("v0.14.9", *downloads.TYPES),
            release("v0.14.10", flatpak, portable),
            release("v0.14.11", mac, draft=True),
            release("v0.14.12", windows, prerelease=True),
            release("latest", *downloads.TYPES),
        ]
        def uploaded(tag, files):
            with TemporaryDirectory() as tmp:
                for name in files:
                    Path(tmp, name).touch()
                keys = []
                downloads.publish(tag, Path(tmp), releases, lambda k, *_: keys.append(k))
                return keys
        self.assertEqual(uploaded("v0.14.10", [flatpak, portable]), [
            "v0.14.10/jap-studio-0.14.10-x86_64.flatpak", f"v0.14.10/{portable}",
            f"latest/{flatpak}", f"latest/{portable}",
        ])
        keys = uploaded("v0.14.9", downloads.TYPES)
        self.assertEqual([k for k in keys if k.startswith("latest/")],
                         [f"latest/{windows}", f"latest/{mac}"])
        self.assertFalse(uploaded("latest", downloads.TYPES))
        self.assertFalse(uploaded("v1.0.0-rc1", downloads.TYPES))


if __name__ == "__main__":
    unittest.main()
