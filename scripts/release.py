#!/usr/bin/env python3
"""The next release from the conventional commits on HEAD since the last v* tag (ADR 0079).

  release.py plan NOTES   prints `version=X.Y.Z` (empty when nothing to release) and writes the notes to NOTES
  release.py test         runs the self-check
"""

import re
import subprocess
import sys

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
    print("ok")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan", notes_path]:
            plan(notes_path)
        case ["test"]:
            test()
        case _:
            sys.exit(__doc__)
