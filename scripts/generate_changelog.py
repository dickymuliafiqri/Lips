#!/usr/bin/env python3
"""Generate one CHANGELOG section for the current release and use it as the
GitHub Release body.

Called by the APK workflow on every push to master:

  prev tag = latest `apk-*` tag except the current one
  commits  = git log <prev>..<HEAD> (or all history if there is no prev tag)
  section  = grouped by conventional-commit prefix

The section is inserted into CHANGELOG.md right under `## [Unreleased]`
(unless --dry-run) and written to the notes file (default: release-notes.md)
with a short header for the GitHub Release body.

Env overrides: CHANGELOG_PATH, NOTES_PATH, RELEASE_TAG, RELEASE_SHA,
PREV_TAG, RELEASE_DATE.
"""
from __future__ import annotations

import os
import re
import subprocess
import sys
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

CATEGORY_ORDER = [
    ("Added", {"feat", "feature"}),
    ("Changed", {"design", "refactor", "style", "perf", "update"}),
    ("Fixed", {"fix", "bugfix", "hotfix"}),
    ("Removed", {"remove", "revert"}),
    ("Documentation", {"docs", "doc"}),
    ("Continuous Integration", {"ci"}),
    ("Tests", {"test", "tests"}),
    ("Chores", {"chore", "build", "misc"}),
]

PREFIX_RE = re.compile(r"^(\w+)(\([^)]*\))?:\s*(.+)$")


def git(*args: str) -> str:
    out = subprocess.run(
        ["git", "-C", str(ROOT), *args],
        capture_output=True,
        text=True,
        check=False,
    )
    return out.stdout.strip()


def categorize(subject: str) -> tuple[str, str]:
    match = PREFIX_RE.match(subject)
    if not match:
        return "Other", subject
    kind, _scope, rest = match.group(1).lower(), match.group(2), match.group(3)
    for label, kinds in CATEGORY_ORDER:
        if kind in kinds:
            return label, rest
    return "Other", rest


def collect_commits(prev_tag: str | None, head: str) -> list[tuple[str, str]]:
    rev_range = f"{prev_tag}..{head}" if prev_tag else head
    raw = git("log", "--reverse", "--pretty=format:%h\t%s", rev_range)
    commits: list[tuple[str, str]] = []
    for line in raw.splitlines():
        if not line.strip():
            continue
        short, _, subject = line.partition("\t")
        subject = subject.strip()
        # Never list the changelog bot's own commits.
        if subject.startswith("chore(changelog):"):
            continue
        commits.append((short.strip(), subject))
    return commits


def build_section(tag: str, release_date: str, commits: list[tuple[str, str]]) -> str:
    groups: dict[str, list[str]] = {}
    for short, subject in commits:
        label, text = categorize(subject)
        text = text.rstrip()
        if text.endswith("."):
            text = text[:-1]
        groups.setdefault(label, []).append(f"- {text} (`{short}`)")

    lines = [f"## [{tag}] - {release_date}", ""]
    if not commits:
        lines.append("- No notable changes.")
        lines.append("")
        return "\n".join(lines)

    ordered = [label for label, _ in CATEGORY_ORDER] + ["Other"]
    for label in ordered:
        items = groups.get(label)
        if not items:
            continue
        lines.append(f"### {label}")
        lines.append("")
        lines.extend(items)
        lines.append("")
    return "\n".join(lines)


def insert_into_changelog(changelog: Path, section: str) -> bool:
    text = changelog.read_text(encoding="utf-8")
    header = "## [Unreleased]"
    idx = text.find(header)
    if idx < 0:
        # Prepend after the title block start.
        new_text = text.replace("# Changelog\n", "# Changelog\n\n" + section, 1)
    else:
        end = idx + len(header)
        # Skip following blank lines so spacing stays single.
        while end < len(text) and text[end] == "\n":
            end += 1
        new_text = text[:end] + "\n\n" + section.rstrip() + "\n\n" + text[end:]
    if new_text == text:
        return False
    changelog.write_text(new_text, encoding="utf-8")
    return True


def main() -> int:
    dry_run = "--dry-run" in sys.argv
    sha = os.environ.get("RELEASE_SHA") or git("rev-parse", "HEAD")
    tag = os.environ.get("RELEASE_TAG") or f"apk-{sha[:7]}"
    release_date = os.environ.get("RELEASE_DATE") or date.today().isoformat()
    changelog = Path(os.environ.get("CHANGELOG_PATH", ROOT / "CHANGELOG.md"))
    notes_path = Path(os.environ.get("NOTES_PATH", ROOT / "release-notes.md"))

    prev_tag = os.environ.get("PREV_TAG") or None
    if not prev_tag:
        # Most recent tag reachable from the parent of the released commit.
        # Date-based sorting breaks when an old release tag was created on a
        # later commit (gh release create points at the branch HEAD when the
        # tag does not exist yet), so ancestry is the source of truth.
        prev_tag = git("describe", "--tags", "--abbrev=0", "--exclude", tag, f"{sha}^") or None
    if not prev_tag:
        # No reachable tag: fall back to the newest tag that is not this one.
        tags = [t for t in git("tag", "--sort=-creatordate").splitlines() if t and t != tag]
        prev_tag = tags[0] if tags else None

    commits = collect_commits(prev_tag, sha)
    section = build_section(tag, release_date, commits)

    notes = (
        f"# Lips {tag}\n\n"
        "Automatic APK build from "
        f"https://github.com/dickymuliafiqri/Lips/commit/{sha}\n\n"
        "Split per ABI build (arm64-v8a only for now). Install the APK matching your device.\n\n"
        + section.rstrip()
        + "\n\nFull changelog: https://github.com/dickymuliafiqri/Lips/blob/master/CHANGELOG.md\n"
    )

    if dry_run:
        print("--- section ---")
        print(section)
        print("--- notes ---")
        print(notes)
        print(f"commits: {len(commits)} (prev tag: {prev_tag or 'none'})")
        return 0

    changed = insert_into_changelog(changelog, section)
    notes_path.write_text(notes, encoding="utf-8")
    print(f"tag={tag} prev={prev_tag or 'none'} commits={len(commits)} changelog_updated={changed}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
