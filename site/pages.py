"""Content sections for the six reference pages in each language."""
from html import escape


def paragraph(text):
    return f"<p>{escape(text)}</p>"


def table(columns, rows):
    head = "".join(f'<th scope="col">{escape(c)}</th>' for c in columns)
    body = []
    for label, *fields in rows:
        cells = "".join(f"<td>{escape(field)}</td>" for field in fields)
        body.append(f'<tr><th scope="row">{escape(label)}</th>{cells}</tr>')
    return f'<table><thead><tr>{head}</tr></thead><tbody>{"".join(body)}</tbody></table>'


def questions(data, keys):
    return "".join(f'<details><summary>{escape(data[key + "_q"])}</summary>'
                   f'{paragraph(data[key + "_a"])}</details>' for key in keys)


def downloads(d):
    rows = []
    for arch, label, setup, portable in d["packages"]:
        rows.append(
            f'<div class="package"><div><h3>Windows {arch}</h3><p>{escape(label)}</p></div>'
            f'<div class="btn-row"><a class="btn btn--primary" aria-label="{d["installer"]} · {arch}" href="{setup}">{d["installer"]}</a>'
            f'<a class="btn btn--secondary" aria-label="{d["portable_label"]} · {arch}" href="{portable}">{d["portable_label"]}</a></div></div>'
        )
    if rows:
        title = f'BlinkView {d["tag"]}'
    else:
        title = d["download_heading"]
        rows.append(f'<a class="btn btn--primary" href="{d["download_link"]}">{d["build"]}</a>')
    yield "packages", title, "".join(rows) + paragraph(d["compatibility"])
    check = paragraph(d["safety_a"])
    if d["hash_link"]:
        sample = d["packages"][0][2].rsplit("/", 1)[1]
        check += (d["hash_link"] + paragraph(d["check_steps"])
                  + f'<pre><code>Get-FileHash .\\{sample} -Algorithm SHA256</code></pre>')
    yield "verify", d["check_heading"], check
    yield "setup", d["install_heading"], (paragraph(d["setup_note"]) + paragraph(d["zip_note"])
                                         + paragraph(d["shell_note"]))


def features(d):
    for section, text, shot, n in (("browse", "browse_text", "film", 1),
                                   ("zoom", "zoom_text", "summit", 0),
                                   ("fit", "reading_text", "reader", 2)):
        name = f'{d["base"]}media/{shot}-{d["code"]}'
        alt = escape(d["chapters"][n][2])
        width, height = [(1560, 838), (1376, 909), (1280, 878)][n]
        picture = (f'<a class="enlarge" href="{name}.webp"><img src="{name}.webp" '
                   f'srcset="{name}-small.webp 700w, {name}.webp {width}w" '
                   f'sizes="(max-width: 760px) 90vw, 800px" width="{width}" height="{height}" '
                   f'loading="lazy" alt="{alt}"></a>')
        heading = "folder_heading" if section == "browse" else section + "_heading"
        yield section, d[heading], paragraph(d[text]) + picture
    yield "formats", d["formats_heading"], paragraph(d["formats_a"]) + paragraph(d["offline_a"])


def guide(d, readme):
    # Reuse the shortcut table shipped in both portable archives.
    source = readme.split("<!-- guide -->")[1].split("<!-- /guide -->")[0]
    rows = [line.strip("| ").split(" | ") for line in source.splitlines() if line.startswith("| ")]
    if len(rows) < 3 or rows[1] != ["---", "---"] or any(len(row) != 2 for row in rows):
        raise ValueError("Check the README shortcut table")
    yield "shortcuts", d["key_heading"], table(rows[0], rows[2:])
    yield "wheel", d["wheel_q"], paragraph(d["wheel_a"]) + paragraph(d["reading_text"])
    yield "settings", d["settings_heading"], (
        paragraph(d["prefs"]) + paragraph(d["prefs_path"])
        + r'<pre><code>%LOCALAPPDATA%\BlinkView\settings-v1.ini</code></pre>'
    )


def faq(d):
    yield "formats", d["formats_heading"], questions(d, ("formats", "format_limit", "limits"))
    yield "installation", d["windows_heading"], questions(d, ("defaults", "wheel", "language", "safety"))
    yield "privacy", d["privacy_heading"], questions(d, ("offline", "disclaimer", "credits"))


def performance(d, measurements):
    # Same-host lake-24MP.jpg zoom comparison, measured before the version bump.
    yield "x64-zoom", d["zoom_bench"], (
        paragraph(d["zoom_context"])
        + table(("x64", "v1.2.0", "5c1c194"), [
            (d["zoom_time"], "135.73 ms", "5.05 ms"),
            (d["peak"], "75.03 MiB", "9.11 MiB"),
        ])
        + paragraph(d["zoom_method"])
        + f'<a href="{d["repo"]}/actions/runs/52972656945/job/164012179060">{d["bench_link"]}</a>'
    )
    # Medians from the v1.2.0 tag run. Never relabel these for a newer release.
    cases = [(d["first"], "33.54", "31.67"), (d["full"], "127.07", "118.93"),
             (d["zoom_time"], "144.96", "5.55"), (d["peak"], "75.02", "10.53")]
    rows = [(label, x + unit, arm + unit) for (label, x, arm), unit in
            zip(cases, (" ms", " ms", " ms", " MiB"), strict=True)]
    yield "jpeg", d["current_bench"], (
        paragraph(d["bench_context"]) + table(("v1.2.0", "x64", "ARM64"), rows)
        + paragraph(d["bench_note"])
        + f'<a href="{d["repo"]}/actions/runs/52903749952">{d["bench_link"]}</a>'
    )
    rows = [(f"{label} · {kind}", f"{first:.2f}", f"{full:.2f}", f"{mem:.2f}") for
            label, (kind, first, full, mem) in zip(d["samples"], measurements, strict=True)]
    columns = (d["sample_label"], d["first"] + " (ms)", d["full"] + " (ms)", d["private"] + " (MiB)")
    yield "samples", d["older_bench"], paragraph(d["hardware"]) + table(columns, rows)
    yield "method", d["method"], (paragraph(d["conditions"]) + paragraph(d["memory"])
                                 + f'<a href="{d["repo"]}/blob/main/docs/performance.md">{d["record"]}</a>')


def changelog(d):
    def version(value):
        return tuple(map(int, value.lstrip("v").split(".")))

    entries = []
    for number, text in sorted(d["revisions"].items(), key=lambda row: version(row[0]), reverse=True):
        if d["tag"] and version(number) > version(d["tag"]):
            continue
        entries.append(f'<li><h3>v{escape(number)}</h3>{paragraph(text)}</li>')
    if d["tag"] and d["tag"][1:] not in d["revisions"]:
        entries.insert(0, f'<li><h3><a href="{d["repo"]}/releases/tag/{d["tag"]}">'
                          f'BlinkView {d["tag"]}</a></h3></li>')
    yield "versions", d["history"], (f'<ol class="history">{"".join(entries)}</ol>'
                                     f'<a href="{d["notes"]}">{d["full_history"]}</a>')
    yield "upgrade", d["install_heading"], paragraph(d["upgrade"])


def article(data, route, measurements, readme):
    sections = {
        "download": downloads(data), "features": features(data), "performance": performance(data, measurements),
        "guide": guide(data, readme), "faq": faq(data), "changelog": changelog(data),
    }
    links, body = [], []
    for key, heading, content in sections[route]:
        links.append(f'<a href="#{key}">{escape(heading)}</a>')
        body.append(f'<section id="{key}"><h2>{escape(heading)}</h2>{content}</section>')
    return {"jumps": "\n".join(links), "sections": "\n".join(body)}
