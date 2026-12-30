"""Build the two static pages. No network, packages or server required."""

import argparse
from hashlib import sha256
from html import escape
import json
from pathlib import Path
import re
import shutil
from string import Template
import tomllib

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
VERSION = "v" + tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["package"]["version"]
# First frame (ms), fitted frame (ms), private memory after settling (MiB).
MEASUREMENTS = [
    ("JPEG", 72.37, 81.66, 9.42),
    ("WebP", 65.74, 65.74, 9.79),
    ("PNG", 75.72, 75.72, 9.68),
    ("PNG", 95.50, 95.50, 5.02),
    ("JPEG", 101.16, 101.16, 10.60),
    ("JPEG", 69.38, 256.99, 10.91),
    ("PNG", 55.91, 55.91, 4.94),
]
SHOTS = [("summit", "1"), ("film", "G"), ("reader", "W"), ("reader2", "PgDn")]
PROGRESSIVE = 5  # 6000 × 4000, the sample highlighted in the comparison.
ASSETS = (
    "LICENSE.txt", "motion/motion.css", "motion/motion.js", "moments/lib.js",
    "moments/moments.js", "moments/counter-rolls/moment.css",
    "moments/counter-rolls/moment.js",
)

# Pixel coordinates on 1860 x 846. Only the part crossing the wordmark is clipped.
RIDGES = {
    "alpine": [(856, 471), (966, 436), (1006, 399), (1033, 398), (1057, 406), (1102, 390),
               (1112, 381), (1125, 378), (1157, 353), (1166, 354), (1181, 361), (1208, 352),
               (1228, 337), (1243, 322), (1257, 313), (1286, 298), (1298, 301), (1303, 305),
               (1340, 320), (1369, 340), (1386, 347), (1415, 357), (1438, 374), (1461, 383),
               (1477, 378), (1508, 392), (1526, 387), (1553, 397), (1595, 371), (1635, 375),
               (1661, 374), (1684, 384), (1713, 369), (1744, 381), (1790, 410), (1860, 439)],
    "tide": [(357, 538), (422, 445), (445, 405), (457, 397), (467, 376), (483, 356),
             (490, 357), (506, 337), (512, 311), (520, 297), (525, 287), (530, 283),
             (536, 300), (542, 306), (545, 327), (569, 368), (570, 377), (577, 384),
             (580, 397), (589, 402), (597, 436), (629, 481), (679, 546)],
    "dune": [(575, 543), (800, 485), (960, 448), (1033, 429), (1076, 413), (1126, 389),
             (1150, 399), (1199, 417), (1282, 443), (1370, 470), (1505, 513)],
}


def gallery(titles, base):
    layers, ridges, thumbs = [], [], []
    for i, ((name, ridge), title) in enumerate(zip(RIDGES.items(), titles, strict=True)):
        src = f"{base}media/{name}.webp"
        priority = "low" if i else "high"
        state = " hidden" if i else ""
        points = ", ".join(f"{x / 18.6:.3f}% {y / 8.46:.3f}%" for x, y in ridge)
        image = f'<img src="{src}" alt="" width="1860" height="846" fetchpriority="{priority}"'
        if i:
            image += ' loading="lazy"'
        layers.append(f'{image} class="scene {name}" aria-hidden="true"{state}>')
        ridges.append(
            f'<div class="crest {name}"{state}>{image} class="ridge" '
            f'style="clip-path:polygon(0 100%, {points}, 100% 100%)"></div>'
        )
        thumbs.append(
            f'<button data-name="{title}" aria-label="{title}" aria-pressed="{str(not i).lower()}">'
            f'<img src="{base}media/{name}-thumb.webp" alt="" width="192" height="88"></button>'
        )
    return "\n".join(layers), "\n".join(ridges), "\n".join(thumbs)


def files(tag):
    prefix = f"BlinkView-{tag}-win-x64"
    return [prefix + "-Setup.exe", prefix + ".zip"]


def manifests(tag):
    return (f"BlinkView-{tag}-SHA256SUMS.txt", "SHA256SUMS.txt")


def release_assets(releases):
    """Only advertise complete stable releases, even while an upload is in progress."""
    candidates = []
    for release in releases:
        tag = release["tag_name"]
        if release["draft"] or release["prerelease"] or not re.fullmatch(r"v\d+\.\d+\.\d+", tag, re.ASCII):
            continue
        names = {a["name"] for a in release["assets"] if a["state"] == "uploaded" and a["size"] > 0}
        if names.issuperset(files(tag)) and not names.isdisjoint(manifests(tag)):
            candidates.append((tuple(map(int, tag[1:].split("."))), tag, names))
    return max(candidates, default=(None, None, set()))[1:]


def tour(data, base, code):
    buttons, frames = [], []
    for index, ((shot, key), (name, text, alt)) in enumerate(zip(SHOTS, data["chapters"], strict=True)):
        width, height = [(1560, 838), (1376, 909), (1280, 878), (1280, 878)][index]
        state = 'aria-selected="false" tabindex="-1"' if index else 'aria-selected="true"'
        hidden = " hidden" if index else ""
        href = f"{base}media/{shot}-{code}.webp"
        buttons.append(
            f'<button role="tab" id="t{index}" aria-controls="s{index}" {state}>'
            f'<span class="chapter-title">{name}<kbd>{key}</kbd></span><span>{text}</span></button>'
        )
        frames.append(
            f'<div role="tabpanel" id="s{index}" aria-labelledby="t{index}"{hidden}>'
            f'<a class="enlarge m-zoom" href="{href}"><img src="{href}" loading="lazy" alt="{alt}" '
            f'srcset="{base}media/{shot}-{code}-small.webp 700w, {href} {width}w" '
            f'sizes="(max-width: 960px) 90vw, (max-width: 1500px) 59vw, 900px" '
            f'width="{width}" height="{height}">'
            '<span class="expand"><svg aria-hidden="true"><use href="#expand"/></svg></span></a></div>'
        )
    return "\n".join(buttons), "\n".join(frames)


def metric_buttons(data):
    labels = [data["first"], data["full"], data["private"]]
    values = MEASUREMENTS[PROGRESSIVE][1:]
    buttons = []
    for i, (label, value, unit) in enumerate(zip(labels, values, ("ms", "ms", "MiB"), strict=True)):
        buttons.append(
            f'<button data-metric="{i}" aria-pressed="{str(i == 0).lower()}" '
            f'aria-label="{label} {value:.2f} {unit}"><span>{label}</span>'
            f'<span class="stat" aria-hidden="true"><span class="t-stat">{value:.2f}</span>'
            f'<small>{unit}</small></span></button>'
        )
    return "\n".join(buttons)


def chart(labels):
    maximum = max(max(row[1:3]) for row in MEASUREMENTS)
    rows = []
    for label, (kind, first, full, memory) in zip(labels, MEASUREMENTS, strict=True):
        highlight = ' class="highlight"' if len(rows) == PROGRESSIVE else ""
        rows.append(
            f'<li{highlight} data-values="{first},{full},{memory}"><span>{label} · {kind}</span>'
            f'<svg class="bar" aria-hidden="true"><rect width="{100 * first / maximum:.2f}%" '
            'height="100%" rx="2"/></svg>'
            f'<span class="value">{first:.2f}</span></li>'
        )
    return "\n".join(rows)


def render(out, repository, code, tag, assets, local=False, site_url=""):
    data = json.loads((SITE / f"{code}.json").read_text("utf-8"))
    zh = code == "zh"
    base = "../" if zh else ""
    page = out / "zh-CN" if zh else out
    page.mkdir(parents=True, exist_ok=True)
    repo = f"https://github.com/{repository}"
    tree = repo + "/blob/main/"
    manual = tree + ("README.zh-CN.md" if zh else "README.md")
    chapters, frames = tour(data, base, code)
    labels = chart(data["samples"])
    landscapes, ridges, thumbs = gallery(data["photos"], base)
    # Content keys keep cached controls in sync with Pages. Offline paths stay literal.
    for name in ("style.css", "landscape.css", "main.js", "gallery.js"):
        version = sha256((out / name).read_bytes()).hexdigest()[:12] if site_url else ""
        data[name.replace(".", "_")] = base + name + (f"?v={version}" if version else "")
    meta = []
    if site_url:
        canonical = escape(site_url.rstrip("/")) + ("/zh-CN/" if zh else "/")
        meta.extend([f'<link rel="canonical" href="{canonical}">',
                     f'<meta property="og:url" content="{canonical}">'])
        for path in ASSETS:
            if path.endswith(".js"):
                meta.append(f'<link rel="modulepreload" href="{base}assets/{path}">')
    data.update(
        page_meta="\n".join(meta),
        base=base, code=code, lang="zh-CN" if zh else "en", other="en" if zh else "zh-CN",
        alternate="../index.html" if zh else "zh-CN/index.html",
        repo=repo, manual=manual, notes=tree + "CHANGELOG.md", contributing=tree + "CONTRIBUTING.md",
        license=tree + "LICENSE", chapters=chapters, frames=frames, rows=labels,
        landscapes=landscapes, ridges=ridges, thumbs=thumbs, first_name=data["photos"][0],
        metrics=metric_buttons(data), explain=data["explanations"][0],
        explanations=escape("|".join(data["explanations"])),
        unit=data["units"][0], units="|".join(data["units"]),
        social=(escape(site_url.rstrip("/")) + "/" if site_url else base) + f"media/summit-{code}.webp",
        hash_link="",
    )
    if tag:
        prefix = base + "../" if local else f"{repo}/releases/download/{tag}/"
        setup, portable = files(tag)
        data.update(download_link=prefix + setup, portable_link=prefix + portable, action_icon="windows",
                    info=f'{tag} · Windows 11 x64 · {data["free"]}')
        for name in manifests(tag):
            if name in assets:
                data["hash_link"] = f'<a href="{prefix}{name}">{data["hash"]}</a>'
                break
    else:
        data.update(download_link=tree + "BUILD.md", portable_link=manual, action_icon="out",
                    action=data["build"], portable=data["guide"],
                    info=f'Windows 11 x64 · {data["availability"]}')
    text = Template((SITE / "index.html").read_text("utf-8")).substitute(data)
    (page / "index.html").write_text(text, "utf-8", newline="\n")


def build(out, repository, releases, local=False, site_url=""):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9_][A-Za-z0-9_.-]*", repository):
        raise ValueError("Expected a GitHub owner/repository name")
    out = out.resolve()
    if out == SITE or out in SITE.parents:
        raise ValueError("Choose a separate build directory")
    if local:
        assets = {p.name for p in out.parent.iterdir() if p.is_file() and p.stat().st_size}
        if not assets.issuperset(files(VERSION)):
            raise FileNotFoundError("Place both Windows packages next to the site directory")
        tag = VERSION
    else:
        tag, assets = release_assets(releases)
    (out / "media").mkdir(parents=True, exist_ok=True)
    for name in ASSETS:
        target = out / "assets" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(SITE / "assets" / name, target)
    for path in (SITE / "style.css", SITE / "main.js", SITE / "gallery.js", SITE / "landscape.css",
                 ROOT / "assets" / "logo.svg"):
        shutil.copyfile(path, out / path.name)
    for name in RIDGES:
        for suffix in ("", "-thumb"):
            path = SITE / "media" / f"{name}{suffix}.webp"
            shutil.copyfile(path, out / "media" / path.name)
    for code in ("en", "zh"):
        for name, _ in SHOTS:
            for suffix in ("", "-small"):
                path = SITE / "media" / f"{name}-{code}{suffix}.webp"
                shutil.copyfile(path, out / "media" / path.name)
        render(out, repository, code, tag, assets, local, site_url)
    print(f'Built en and zh-CN in {out} ({tag or "source only"})')


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--site-url", default="", help="Public site URL for the shared preview image")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--releases", type=Path, help="JSON from the GitHub Releases API")
    group.add_argument("--local", action="store_true", help="Use release files in the parent folder")
    args = parser.parse_args()
    releases = json.loads(args.releases.read_text("utf-8-sig")) if args.releases else []
    build(args.out, args.repository, releases, args.local, args.site_url)
