"""Audit the generated Pages artifact, including internal links, before deployment."""
import argparse
from html.parser import HTMLParser
import json
import os
from pathlib import Path
from urllib.parse import urljoin, urlsplit
import xml.etree.ElementTree as ET

import seo


class Page(HTMLParser):
    def __init__(self, file):
        super().__init__()
        self.tags = {}
        self.ids = set()
        self.text = {}
        self.active = None
        self.feed(file.read_text("utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        self.tags.setdefault(tag, []).append(attrs)
        if "id" in attrs:
            assert attrs["id"] not in self.ids, ("duplicate id", attrs["id"])
            self.ids.add(attrs["id"])
        if tag == "title" or (tag == "script" and attrs.get("type") == "application/ld+json"):
            assert tag not in self.text, ("duplicate", tag)
            self.active = tag
            self.text[tag] = ""

    def handle_endtag(self, tag):
        if tag == self.active:
            self.active = None

    def handle_data(self, text):
        if self.active:
            self.text[self.active] += text

    def values(self, tag, key, **match):
        return [a[key] for a in self.tags.get(tag, [])
                if key in a and all(a.get(k) == v for k, v in match.items())]


def audit(out, site_url, verification=""):
    root = seo.website(site_url)
    assert root, "A public site URL is required"
    pages = {root + seo.path(code, route): (code, route, Page(out / seo.path(code, route) / "index.html"))
             for route in seo.ROUTES for code in seo.LANGUAGES}
    locations = ET.parse(out / "sitemap.xml").findall(f".//{{{seo.SITEMAPS}}}loc")
    assert sorted(x.text for x in locations) == sorted(pages), "Missing, duplicate or unknown sitemap URL"
    titles, descriptions = set(), set()
    for url, (code, route, page) in pages.items():
        lang = seo.LANGUAGES[code]
        assert page.values("html", "lang") == [lang], url
        assert len(page.tags.get("h1", [])) == 1, url
        assert page.values("link", "href", rel="canonical") == [url], url
        expected = {loc: root + seo.path(c, route) for c, loc in seo.LANGUAGES.items()}
        expected["x-default"] = expected["en"]
        alternates = [a for a in page.tags["link"] if a.get("rel") == "alternate"]
        assert len(alternates) == 3 and {a["hreflang"]: a["href"] for a in alternates} == expected, url
        title = page.text["title"].strip()
        description, = page.values("meta", "content", name="description")
        assert "BlinkView" in title and title not in titles, url
        assert description.strip() and description not in descriptions, url
        titles.add(title)
        descriptions.add(description)
        tags = {t.get("name", t.get("property", "")).lower(): t.get("content", "") for t in page.tags["meta"]}
        for name in ("robots", "googlebot"):
            assert not {"none", "noindex"}.intersection(tags.get(name, "").lower().replace(",", " ").split()), url
        assert tags["og:url"] == url and tags["og:title"] == tags["twitter:title"] == title, url
        assert tags["og:description"] == tags["twitter:description"] == description, url
        image = tags["og:image"]
        assert tags["twitter:image"] == image and tags["og:image:alt"] and image.startswith(root + "media/"), url
        assert (out / image[len(root):]).is_file(), image
        token = page.values("meta", "content", name="google-site-verification")
        assert token == ([verification] if verification and url == root else []), "Incorrect verification scope"
        graph = json.loads(page.text["script"])
        assert graph["@context"] == "https://schema.org", url
        nodes = {node["@type"]: node for node in graph["@graph"]}
        assert nodes["WebPage"]["url"] == url and nodes["WebPage"]["inLanguage"] == lang, url
        if not route:
            assert nodes["WebSite"]["url"] == root, url
        else:
            assert nodes["WebPage"]["breadcrumb"]["itemListElement"][-1]["item"] == url, url
        if route in ("", "download"):
            app = nodes["SoftwareApplication"]
            assert app["name"] == "BlinkView" and app["offers"]["price"] == 0, url
            if "softwareVersion" in app:
                assert app["downloadUrl"] == root + seo.path(code, "download"), url
                assert any("/releases/download/v" + app["softwareVersion"] + "/" in a
                           for a in page.values("a", "href")), url

        targets = set()
        for tag, key in (("a", "href"), ("img", "src"), ("script", "src"), ("link", "href")):
            for raw in page.values(tag, key):
                target = urlsplit(urljoin(url, raw))
                assert target.scheme == "https", raw
                if target.netloc == "github.com":
                    continue
                full = target._replace(query="", fragment="").geturl()
                assert full.startswith(root), (url, raw)
                if tag == "a":
                    assert full in pages or full.startswith(root + "media/"), (url, raw)
                    targets.add(full)
                    if target.fragment:
                        assert target.fragment in pages[full][2].ids, (url, raw)
                if full not in pages:
                    assert (out / full[len(root):]).is_file(), (url, raw)
        assert set(expected.values()) - {url} <= targets, ("missing language switch", url)
        if not route:
            assert all(root + seo.path(code, r) in targets for r in seo.ROUTES), ("orphan page", url)
    print(f"Verified {len(pages)} pages, sitemap, language pairs, metadata, structured data and links")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--site-url", required=True)
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("Run the audit without -O")
    audit(args.out, args.site_url, os.environ.get("GOOGLE_SITE_VERIFICATION", ""))
