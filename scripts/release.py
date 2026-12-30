"""Create a draft from CI or publish its independently verified attachments."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
import tomllib

MANIFEST = "SHA256SUMS.txt"


def packages(tag):
    prefix = f"BlinkView-{tag}-win-x64"
    return (prefix + "-Setup.exe", prefix + ".zip")


def verify(tag, files, approved=None):
    names = packages(tag)
    if set(files) != {*names, MANIFEST} or not all(files.values()):
        raise ValueError("Expected exactly the installer, ZIP and manifest")
    manifest = files[MANIFEST]
    digest = sha256(manifest).hexdigest()
    if approved is not None and approved != digest:
        raise ValueError("Draft manifest differs from the independent build")
    expected = [f"{sha256(files[name]).hexdigest()}  {name}" for name in names]
    if manifest.decode("ascii").splitlines() != expected:
        raise ValueError("Release file name or SHA-256 mismatch")
    return digest


def notes(tag):
    text = Path("CHANGELOG.md").read_text("utf-8")
    _, heading, section = text.partition(f"\n## {tag[1:]}\n")
    body = section.partition("\n## ")[0].strip()
    if not heading or not body:
        raise ValueError("Missing changelog section")
    return body


def publish(tag, title, body, approved):
    # Drafts are visible to maintainers on the list endpoint. Address the
    # selected release and its assets by ID throughout the final check.
    api = f"repos/{os.environ['GITHUB_REPOSITORY']}/releases"
    releases = json.loads(subprocess.check_output(["gh", "api", api + "?per_page=100"]))
    matches = [r for r in releases if r["tag_name"] == tag]
    if len(matches) != 1 or not matches[0]["draft"] or matches[0]["prerelease"]:
        raise ValueError("Expected one unpublished stable draft")
    draft = matches[0]
    if draft["name"] != title or draft["body"].replace("\r\n", "\n").strip() != body:
        raise ValueError("Draft notes or title changed")
    assets = draft["assets"]
    if len(assets) != 3 or any(a["state"] != "uploaded" for a in assets):
        raise ValueError("Incomplete draft")
    files = {a["name"]: subprocess.check_output([
        "gh", "api", f"{api}/assets/{a['id']}", "-H", "Accept: application/octet-stream"
    ]) for a in assets}
    verify(tag, files, approved)
    subprocess.run(["gh", "api", f"{api}/{draft['id']}", "--method", "PATCH",
                    "-F", "draft=false", "-f", "make_latest=true", "--jq", ".html_url"], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--draft", type=Path, help="directory containing the CI artifact")
    mode.add_argument("--publish", metavar="SHA256", help="approved manifest digest")
    args = parser.parse_args()
    tag = args.tag
    version = tomllib.loads(Path("Cargo.toml").read_text("utf-8"))["package"]["version"]
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag, re.ASCII) or tag != f"v{version}":
        parser.error("Expected a stable tag matching Cargo.toml")
    ref = f"refs/tags/{tag}"
    if subprocess.check_output(["git", "cat-file", "-t", ref]).strip() != b"tag":
        parser.error("Expected an annotated tag")
    commit = subprocess.check_output(["git", "rev-parse", ref + "^{commit}"]).decode().strip()
    if commit != subprocess.check_output(["git", "rev-parse", "HEAD"]).decode().strip():
        parser.error("The release tag must point to the checked-out commit")
    title, body = f"BlinkView {tag}", notes(tag)
    if args.draft:
        files = {p.name: p.read_bytes() for p in args.draft.iterdir()}
        print(f"Manifest SHA-256: {verify(tag, files)}", flush=True)
        subprocess.run(["gh", "release", "create", tag, "--verify-tag", "--target", commit,
                        "--draft", "--title", title, "--notes-file", "-",
                        *(args.draft / name for name in (*packages(tag), MANIFEST))],
                       input=body.encode("utf-8"), check=True)
    else:
        publish(tag, title, body, args.publish)


if __name__ == "__main__":
    main()
