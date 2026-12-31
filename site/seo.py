"""A single route list for HTML links, language pairs and the public sitemap."""
from html import escape
import json
from pathlib import Path
import re
from urllib.parse import urlsplit
import xml.etree.ElementTree as ET

ROUTES = ("", "download", "features", "performance", "guide", "faq", "changelog")
LANGUAGES = {"en": "en", "zh": "zh-CN"}
SITEMAPS = "http://www.sitemaps.org/schemas/sitemap/0.9"


def path(code, route):
    return ("zh-CN/" if code == "zh" else "") + (route + "/" if route else "")


def link(base, code, route, public):
    # The same export also works when opened directly from disk.
    target = base + path(code, route)
    return (target or "./") if public else target + "index.html"


def website(url):
    if not url:
        return ""
    loc = urlsplit(url)
    if (loc.scheme != "https" or not loc.hostname or loc.username or loc.password
            or loc.query or loc.fragment or re.search(r'[\s<>"\\]', url)):
        raise ValueError("Expected an absolute HTTPS site URL")
    return url.rstrip("/") + "/"


def sitemap(out: Path, root):
    urls = ET.Element("urlset", xmlns=SITEMAPS)
    for code in LANGUAGES:
        for route in ROUTES:
            ET.SubElement(ET.SubElement(urls, "url"), "loc").text = root + path(code, route)
    ET.indent(urls)
    ET.ElementTree(urls).write(out / "sitemap.xml", encoding="utf-8", xml_declaration=True)


def metadata(root, code, route, data, tag, verification):
    if not root:
        return ""
    canonical = root + path(code, route)
    lang = LANGUAGES[code]
    tags = [f'<link rel="canonical" href="{escape(canonical)}">',
            f'<meta property="og:url" content="{escape(canonical)}">']
    for key, locale in (*LANGUAGES.items(), ("en", "x-default")):
        url = root + path(key, route)
        tags.append(f'<link rel="alternate" hreflang="{locale}" href="{escape(url)}">')
    if verification and not route and code == "en":
        if not re.fullmatch(r"[A-Za-z0-9_-]+", verification):
            raise ValueError("Expected only the Search Console HTML tag's content value")
        tags.append(f'<meta name="google-site-verification" content="{verification}">')

    site_id = root + "#website"
    app_id = root + "#software"
    page = {
        "@type": "WebPage", "@id": canonical + "#page", "url": canonical,
        "inLanguage": lang, "name": data["page_title"], "description": data["description"],
        "isPartOf": {"@id": site_id}, "about": {"@id": app_id},
    }
    graph = [page]
    if not route:
        graph.append({"@type": "WebSite", "@id": site_id, "name": "BlinkView", "url": root,
                      "inLanguage": list(LANGUAGES.values())})
    else:
        page["breadcrumb"] = {
            "@type": "BreadcrumbList", "itemListElement": [
                {"@type": "ListItem", "position": 1, "name": "BlinkView", "item": root + path(code, "")},
                {"@type": "ListItem", "position": 2, "name": data["heading"], "item": canonical},
            ],
        }
    if route in ("", "download"):
        app = {
            "@type": "SoftwareApplication", "@id": app_id, "name": "BlinkView",
            "applicationCategory": "MultimediaApplication", "operatingSystem": "Windows",
            "url": root, "sameAs": data["repo"], "screenshot": root + f"media/summit-{code}.webp",
            "isAccessibleForFree": True, "license": data["license"],
            "offers": {"@type": "Offer", "price": 0, "priceCurrency": "USD"},
        }
        if tag:
            app.update(softwareVersion=tag[1:], downloadUrl=root + path(code, "download"),
                       releaseNotes=root + path(code, "changelog"))
        graph.append(app)
        page["mainEntity"] = {"@id": app_id}
    graph_json = json.dumps({"@context": "https://schema.org", "@graph": graph},
                            ensure_ascii=False, separators=(",", ":")).replace("<", r"\u003c")
    tags.append(f'<script type="application/ld+json">{graph_json}</script>')
    return "\n".join(tags)
