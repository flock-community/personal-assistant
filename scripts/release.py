#!/usr/bin/env python3
"""The next release from the conventional commits on HEAD since the last v* tag (ADR 0079).

  release.py plan NOTES   prints `version=X.Y.Z` (empty when nothing to release) and writes the notes to NOTES
  release.py latest-json CONFIG BUNDLE OUT [NOTES]
                          copies the newest signed AppImage in BUNDLE to OUT and writes the Tauri updater's latest.json
                          beside it, with its URL next to the endpoint in CONFIG (ADR 0082)
  release.py test         runs the self-check
"""

import json
import re
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

HEADER = re.compile(r"^(?P<type>\w+)(?:\((?P<scope>[^)]*)\))?(?P<bang>!)?: (?P<subject>.+)$")
SECTIONS = {"feat": "Features", "fix": "Fixes", "perf": "Performance"}
BREAKING_FOOTER = re.compile(r"^BREAKING[ -]CHANGE: ", re.MULTILINE)
VERSION_TAG = re.compile(r"v\d+\.\d+\.\d+")


def parse(subject, body):
    match = HEADER.match(subject)
    if not match:
        return None
    breaking = bool(match["bang"]) or bool(BREAKING_FOOTER.search(body))
    return match["type"], match["scope"], match["subject"], breaking


def next_version(last, commits):
    released = [c for c in commits if c[0] in SECTIONS]
    if not released:
        return None
    major, minor, patch = map(int, last.split("."))
    if any(c[3] for c in commits):
        return f"{major + 1}.0.0"
    if any(c[0] == "feat" for c in released):
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def line(scope, subject, breaking):
    return f"- {f'**{scope}:** ' if scope else ''}{subject}{' (breaking)' if breaking else ''}"


def notes(commits):
    other_breaking = [line(*c[1:]) for c in commits if c[3] and c[0] not in SECTIONS]
    sections = ["## Breaking changes\n\n" + "\n".join(other_breaking)] if other_breaking else []
    for kind, title in SECTIONS.items():
        lines = [line(*c[1:]) for c in commits if c[0] == kind]
        if lines:
            sections.append(f"## {title}\n\n" + "\n".join(lines))
    return "\n\n".join(sections) + "\n"


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout


def plan(notes_path):
    tags = git("tag", "--list", "v*", "--merged", "HEAD", "--sort=-v:refname").split()
    tags = [tag for tag in tags if VERSION_TAG.fullmatch(tag)]
    last, since = (tags[0][1:], f"{tags[0]}..HEAD") if tags else ("0.0.0", "HEAD")
    log = git("log", "--no-merges", "--reverse", "--format=%s%x1f%b%x1e", since)
    commits = [
        c for c in (parse(*entry.strip("\n").split("\x1f", 1)) for entry in log.split("\x1e") if entry.strip()) if c
    ]
    version = next_version(last, commits)
    if version:
        with open(notes_path, "w") as f:
            f.write(notes(commits))
    print(f"version={version or ''}")


def appimage_version(name):
    """The version in the name Tauri gives an AppImage: `<product>_<version>_<arch>.AppImage`."""
    return name.rsplit("_", 2)[1]


def asset_url(endpoint, asset):
    """An asset of the release whose latest.json the endpoint serves, beside it."""
    return f"{endpoint.rsplit('/', 1)[0]}/{asset}"


# ponytail: one platform, the AppImage on x86_64, until a release carries another build.
def latest_json(version, notes, pub_date, signature, url):
    return {
        "version": version,
        "notes": notes,
        "pub_date": pub_date,
        "platforms": {"linux-x86_64": {"signature": signature, "url": url}},
    }


def write_latest_json(config_path, bundle_dir, out_dir, notes_path=None):
    appimages = sorted(Path(bundle_dir).glob("*.AppImage"), key=lambda path: path.stat().st_mtime)
    if not appimages:
        sys.exit(f"no AppImage in {bundle_dir}: run make desktop-appimage first")
    appimage = appimages[-1]
    signature = appimage.with_name(appimage.name + ".sig")
    if not signature.is_file():
        sys.exit(f"{appimage} is not signed: build it with TAURI_SIGNING_PRIVATE_KEY set")
    version = appimage_version(appimage.name)
    asset = f"personal-assistant_{version}_amd64.AppImage"
    endpoint = json.loads(Path(config_path).read_text())["plugins"]["updater"]["endpoints"][0]
    out = Path(out_dir)
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    shutil.copyfile(appimage, out / asset)
    shutil.copyfile(signature, out / f"{asset}.sig")
    pub_date = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    notes = Path(notes_path).read_text() if notes_path else ""
    manifest = latest_json(version, notes, pub_date, signature.read_text(), asset_url(endpoint, asset))
    (out / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"{out}/latest.json: version {version}, {asset_url(endpoint, asset)}")


def test():
    feat = parse("feat(client): a button", "")
    fix = parse("fix: a crash", "")
    perf = parse("perf: faster", "")
    docs = parse("docs: words", "")
    assert feat == ("feat", "client", "a button", False)
    assert parse("Merge pull request #1 from x", "") is None
    assert parse("refactor!: drop the v1 route", "")[3]
    assert parse("fix: x", "BREAKING CHANGE: y")[3]
    assert not parse("fix: x", "this is no BREAKING CHANGE for clients")[3]

    assert next_version("1.2.3", [docs]) is None
    assert next_version("1.2.3", [docs, perf]) == "1.2.4"
    assert next_version("1.2.3", [fix, feat]) == "1.3.0"
    assert next_version("1.2.3", [fix, parse("feat!: new contract", "")]) == "2.0.0"
    assert next_version("0.0.0", [feat]) == "0.1.0"

    assert notes([feat, docs, fix, perf]) == (
        "## Features\n\n- **client:** a button\n\n## Fixes\n\n- a crash\n\n## Performance\n\n- faster\n"
    )
    assert notes([parse("refactor!: drop the v1 route", ""), fix]) == (
        "## Breaking changes\n\n- drop the v1 route (breaking)\n\n## Fixes\n\n- a crash\n"
    )

    assert appimage_version("Personal Assistant_1.2.3_amd64.AppImage") == "1.2.3"
    endpoint = "https://github.com/o/r/releases/latest/download/latest.json"
    assert asset_url(endpoint, "a_1.2.3.AppImage") == "https://github.com/o/r/releases/latest/download/a_1.2.3.AppImage"
    assert latest_json("1.2.3", "n", "2026-01-02T03:04:05Z", "sig", "u") == {
        "version": "1.2.3",
        "notes": "n",
        "pub_date": "2026-01-02T03:04:05Z",
        "platforms": {"linux-x86_64": {"signature": "sig", "url": "u"}},
    }
    print("ok")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan", notes_path]:
            plan(notes_path)
        case ["latest-json", config_path, bundle_dir, out_dir, *notes_path] if len(notes_path) <= 1:
            write_latest_json(config_path, bundle_dir, out_dir, *notes_path)
        case ["test"]:
            test()
        case _:
            sys.exit(__doc__)
