"""Release selection and project-relative asset checks for GitHub Pages."""

from html.parser import HTMLParser
import json
from pathlib import Path
import tempfile
import unittest
from urllib.parse import urlparse

import build
import check_seo
import seo


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.urls = []
        self.ids = set()
        self.targets = []

    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if "id" in values:
            self.ids.add(values["id"])
        self.urls.extend(values[key] for key in ("href", "src") if key in values)
        if "aria-controls" in values:
            self.targets.append(values["aria-controls"])


def release(version, **fields):
    assets = [{"name": filename, "size": 1024, "state": "uploaded"}
              for filename in build.files(version) + ["SHA256SUMS.txt"]]
    return dict({"tag_name": version, "assets": assets, "prerelease": False, "draft": False}, **fields)


class Website(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.out = Path(temp.name) / "public"

    def pages(self, releases, **kwargs):
        build.build(self.out, "test-owner/ImageViewer", releases, **kwargs)
        expected = {"index.html", "zh-CN/index.html", "logo.svg", "style.css",
                    "main.js", "landscape.css", "gallery.js", "nav.js", "article.css"}
        expected.update(f"{folder}{route}/index.html" for folder in ("", "zh-CN/")
                        for route in ("download", "features", "performance", "guide", "faq", "changelog"))
        expected.update("assets/" + name for name in build.ASSETS)
        expected.update(f"media/{name}{suffix}.webp" for name in build.RIDGES
                        for suffix in ("", "-thumb"))
        expected.update(f"media/{shot}-{locale}{suffix}.webp" for shot, _ in build.SHOTS
                        for locale in ("en", "zh") for suffix in ("", "-small"))
        published = {p.relative_to(self.out).as_posix() for p in self.out.rglob("*") if p.is_file()}
        self.assertEqual(published, expected)
        for lang in ("", "zh-CN"):
            for route in seo.ROUTES[1:]:
                subpage = self.out / lang / route / "index.html"
                links = Links()
                links.feed(subpage.read_text("utf-8"))
                for url in links.urls:
                    if not url.startswith(("https://", "#")):
                        self.assertTrue((subpage.parent / url).is_file(), url)
            page = self.out / lang / "index.html"
            source = page.read_text("utf-8")
            links = Links()
            links.feed(source)
            self.assertTrue(links.ids.issuperset(links.targets))
            for url in links.urls:
                if url.startswith("#"):
                    self.assertIn(url[1:], links.ids)
                elif url.startswith("https://"):
                    self.assertEqual(urlparse(url).netloc, "github.com")
                    repo = "https://github.com/test-owner/ImageViewer"
                    self.assertTrue(url == repo or url.startswith(repo + "/"), url)
                else:
                    self.assertFalse(urlparse(url).scheme)
                    self.assertFalse(url.startswith("/"))
                    self.assertTrue((page.parent / url).is_file(), url)
            yield source

    def test_unreleased(self):
        broken = release("v2.0.0")
        broken["assets"][1]["state"] = "starter"
        empty = release("v2.2.0")
        empty["assets"][0]["size"] = 0
        releases = [broken, empty, release("v3.0.0", prerelease=True),
                    release("v4.0.0", draft=True), release("v5.0.0", tag_name="v5.0.0-beta"),
                    release("v1.0.0", tag_name="v1.0.0/../bad")]
        for page in self.pages(releases):
            self.assertNotIn("/releases/download/", page)
            self.assertIn("blob/main/BUILD.md", page)

    def test_deployment_keeps_the_project_path(self):
        base = "https://test-owner.github.io/ImageViewer/"
        build.build(self.out, "test-owner/ImageViewer", [release("v1.0.3")], site_url=base)
        for subdir, locale in (("", "en"), ("zh-CN/", "zh")):
            page = (self.out / subdir / "index.html").read_text("utf-8")
            self.assertIn(f'<link rel="canonical" href="{base}{subdir}">', page)
            self.assertIn(f'content="{base}media/summit-{locale}.webp"', page)
            self.assertIn(f'content="{base}{subdir}"', page)
            links = Links()
            links.feed(page)
            versioned = [urlparse(url) for url in links.urls if "?v=" in url]
            self.assertEqual({Path(url.path).name for url in versioned},
                             {"style.css", "landscape.css", "main.js", "gallery.js", "nav.js"})
            for url in versioned:
                self.assertRegex(url.query, r"^v=[0-9a-f]{12}$")
                self.assertTrue((self.out / subdir / url.path).is_file())

    def test_public_site_and_verification(self):
        base = "https://test-owner.github.io/ImageViewer"
        token = "test_token-123"
        build.build(self.out, "test-owner/ImageViewer", [release("v1.2.0")],
                    site_url=base, verification=token)
        check_seo.audit(self.out, base, token)
        for code in seo.LANGUAGES:
            html = (self.out / seo.path(code, "download") / "index.html").read_text("utf-8")
            for name in build.files("v1.2.0") + ["SHA256SUMS.txt"]:
                self.assertIn("/releases/download/v1.2.0/" + name, html)
        with self.assertRaises(ValueError):
            build.build(self.out, "test-owner/ImageViewer", [], site_url=base, verification='"><script>')
        with self.assertRaises(ValueError):
            build.build(self.out, "test-owner/ImageViewer", [], site_url=base, local=True)

    def test_sitemap_and_alternates_must_match(self):
        base = "https://test-owner.github.io/ImageViewer/"
        build.build(self.out, "test-owner/ImageViewer", [], site_url=base)
        check_seo.audit(self.out, base)
        page = self.out / "guide/index.html"
        html = page.read_text("utf-8")
        self.assertNotIn('"softwareVersion"', (self.out / "index.html").read_text("utf-8"))
        page.write_text(html.replace(base + "zh-CN/guide/", "../zh-CN/guide/"), "utf-8")
        with self.assertRaises(AssertionError):
            check_seo.audit(self.out, base)
        page.write_text(html, "utf-8")
        sitemap = self.out / "sitemap.xml"
        sitemap.write_text(sitemap.read_text("utf-8").replace("/guide/", "/faq/"), "utf-8")
        with self.assertRaises(AssertionError):
            check_seo.audit(self.out, base)

    def test_stable_downloads(self):
        current = release("v1.10.0")
        current["assets"][0]["browser_download_url"] = "https://invalid.example/test"
        releases = [current, release("v1.9.0"), release("v2.0.0", assets=[])]
        for page in self.pages(releases):
            self.assertNotIn("invalid.example", page)
            for filename in build.files("v1.10.0") + ["SHA256SUMS.txt"]:
                self.assertIn("/releases/download/v1.10.0/" + filename, page)

    def test_incomplete_upload_keeps_previous_stable(self):
        stable = release("v1.0.3")
        for missing in range(3):
            next_release = release("v1.0.4")
            del next_release["assets"][missing]
            for page in self.pages([next_release, stable]):
                self.assertNotIn("/releases/download/v1.0.4/", page)
                self.assertIn("/releases/download/v1.0.3/SHA256SUMS.txt", page)

    def test_dual_architecture_downloads(self):
        version = "v1.2.0"
        legacy = release("v1.1.0")
        self.assertEqual(len(build.files(version)), 4)
        for missing in range(5):
            candidate = release(version)
            del candidate["assets"][missing]
            for page in self.pages([candidate, legacy]):
                self.assertIn("/releases/download/v1.1.0/", page)
                self.assertNotIn("/releases/download/v1.2.0/", page)
                self.assertNotIn("-win-arm64", page)
        for page in self.pages([release(version)]):
            for name in build.files(version):
                expected = 2 if name.endswith("-Setup.exe") else 1
                self.assertEqual(page.count(f'/releases/download/{version}/{name}"'), expected)
            hero, footer = page.split('<footer id="install"', 1)
            for arch in ("x64", "arm64"):
                self.assertIn(f"win-{arch}-Setup.exe", hero)
                self.assertIn(f"win-{arch}-Setup.exe", footer)
                self.assertIn(f"win-{arch}.zip", footer)

    def test_patch_downloads_and_history_follow_publication(self):
        patch = release("v1.2.1", draft=True)
        for draft, tag in ((True, "v1.2.0"), (False, "v1.2.1")):
            patch["draft"] = draft
            pages = list(self.pages([patch, release("v1.2.0")]))
            for folder, home in zip(("", "zh-CN"), pages, strict=True):
                root = self.out / folder
                download = (root / "download/index.html").read_text("utf-8")
                history = (root / "changelog/index.html").read_text("utf-8")
                self.assertEqual("<h3>v1.2.1</h3>" in history, not draft)
                for name in build.files(tag) + ["SHA256SUMS.txt"]:
                    link = f"/releases/download/{tag}/{name}"
                    self.assertIn(link, home)
                    self.assertIn(link, download)

    def test_versioned_manifest_and_no_downgrade(self):
        stable = release("v2.0.0")
        name = "BlinkView-v2.0.0-SHA256SUMS.txt"
        stable["assets"][-1]["name"] = name
        for page in self.pages([release("v1.99.999"), stable, release("v2.1.0", draft=True)]):
            self.assertIn("/releases/download/v2.0.0/" + name, page)
            self.assertNotIn("/releases/download/v2.1.0/", page)

    def test_highlighted_sample_data_matches_the_chart(self):
        kind, first, fitted, memory = build.MEASUREMENTS[build.PROGRESSIVE]
        self.assertEqual((kind, first, fitted, memory), ("JPEG", 53.11, 164.64, 7.22))
        for page in self.pages([]):
            for value, unit in ((first, "ms"), (fitted, "ms"), (memory, "MiB")):
                self.assertIn(f' {value:.2f} {unit}"', page)
            self.assertIn(f'class="highlight" data-values="{first},{fitted},{memory}"', page)

    def test_local_downloads(self):
        with self.assertRaises(FileNotFoundError):
            build.build(self.out, "test-owner/ImageViewer", [], local=True)
        for name in build.files(build.VERSION):
            (self.out.parent / name).write_bytes(b"local")
        for page in self.pages([], local=True):
            self.assertNotIn("/releases/download/", page)
            self.assertIn("../BlinkView-", page)

    def test_locale_structure(self):
        def read(code):
            return json.loads((build.SITE / f"{code}.json").read_text("utf-8"))

        english, chinese = read("en"), read("zh")
        self.assertEqual(english.keys(), chinese.keys())
        for key in ("pages", "revisions"):
            self.assertEqual(english[key].keys(), chinese[key].keys())
        self.assertEqual(set(english["pages"]), set(seo.ROUTES) - {""})
        for key in ("chapters", "samples", "units", "photos", "explanations"):
            self.assertEqual(len(english[key]), len(chinese[key]))
        for locale in (english, chinese):
            self.assertEqual(len(locale["explanations"]), len(locale["units"]))
            self.assertEqual(len(locale["samples"]), len(build.MEASUREMENTS))

    def test_disclaimer_matches_packaged_guide_and_setup(self):
        strings = (build.ROOT / "scripts/installer/strings.nsh").read_text("utf-8")
        guides = [("README.md", "Disclaimer", "1033", " "),
                  ("README.zh-CN.md", "免责声明", "2052", "")]
        for page, (filename, heading, locale, space) in zip(self.pages([]), guides, strict=True):
            readme = (build.ROOT / filename).read_text("utf-8")
            guide = readme.split("<!-- guide -->")[1].split("<!-- /guide -->")[0]
            notice = guide.split(f"## {heading}\n")[1].split("\n## ")[0].strip()
            self.assertIn("AI", notice)
            self.assertIn(notice.replace("\n\n", space), page)
            message = notice.replace("\n", r"$\r$\n")
            self.assertIn(f'LangString BV_Disclaimer {locale} "{message}"', strings)

    def test_local_manifest_matches_version(self):
        versioned = f"BlinkView-{build.VERSION}-SHA256SUMS.txt"
        for name in build.files(build.VERSION) + ["SHA256SUMS.txt", versioned]:
            (self.out.parent / name).write_bytes(b"local")
        for page in self.pages([], local=True):
            self.assertIn("/" + versioned, page)
            self.assertNotIn("/SHA256SUMS.txt", page)


if __name__ == "__main__":
    unittest.main()
