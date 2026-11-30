#!/usr/bin/env python3
"""Focused security scanner — scans only files changed since last commit.

Usage: python security-scan.py [directory]
Falls back to scanning all files if not in a git repo.
Requirements: Python 3.9+, no external dependencies.
"""

import os
import subprocess
import sys
from pathlib import Path

# Import shared logic from validate.py
# When run standalone, add parent to path
sys.path.insert(0, str(Path(__file__).parent))
from validate import EXTENSION_CHECKERS as VALIDATE_CHECKERS, Finding

# JSX and TSX use the same JavaScript and TypeScript checks in this scanner.
EXTENSION_CHECKERS = {
    **VALIDATE_CHECKERS,
    ".jsx": VALIDATE_CHECKERS[".js"],
    ".tsx": VALIDATE_CHECKERS[".ts"],
}


def get_changed_files(directory: Path) -> list[Path] | None:
    """Return changed paths relative to the requested directory, or None outside Git."""
    try:
        root = subprocess.run(
            ["git", "rev-parse", "--show-toplevel"], cwd=directory,
            capture_output=True, text=True,
        )
    except FileNotFoundError:
        return None
    if root.returncode != 0:
        return None

    head = subprocess.run(
        ["git", "rev-parse", "--verify", "HEAD"], cwd=directory,
        capture_output=True, text=True,
    )
    diff = ["git", "diff", "--name-only", "-z", "--relative"]
    if head.returncode == 0:
        diff.append("HEAD")
    commands = [
        diff + ["--", "."],
        ["git", "diff", "--cached", "--name-only", "-z", "--relative", "--", "."],
        ["git", "ls-files", "--others", "--exclude-standard", "-z", "--", "."],
    ]
    paths = set()
    for command in commands:
        result = subprocess.run(command, cwd=directory, capture_output=True, text=True)
        if result.returncode != 0:
            raise RuntimeError(result.stderr.strip() or "git could not enumerate changed files")
        paths.update(name for name in result.stdout.split("\0") if name)
    return [directory / name for name in sorted(paths)]


def scan_files(files: list[Path]) -> tuple[list[Finding], int]:
    """Scan a specific list of files."""
    all_findings: list[Finding] = []
    scanned_count = 0

    for filepath in files:
        if not filepath.is_file():
            continue

        ext = filepath.suffix
        checkers = EXTENSION_CHECKERS.get(ext)
        if not checkers:
            continue

        try:
            content = filepath.read_text(encoding="utf-8", errors="ignore")
        except OSError as exc:
            raise RuntimeError(f"could not read {filepath}: {exc}") from exc

        scanned_count += 1
        for checker in checkers:
            all_findings.extend(checker(filepath, content))

    return all_findings, scanned_count


def main() -> int:
    directory = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.cwd()

    if not directory.is_dir():
        print(f"Error: {directory} is not a directory")
        return 1

    try:
        changed_files = get_changed_files(directory)
    except RuntimeError as exc:
        print(f"ERROR — scan could not enumerate changed files: {exc}", file=sys.stderr)
        return 1

    if changed_files is not None:
        print(f"Scanning {len(changed_files)} changed file(s)...")
        files = changed_files
        unsupported = sum(1 for file in files if file.is_file() and file.suffix not in EXTENSION_CHECKERS)
        if unsupported:
            print(f"SKIP — {unsupported} changed file(s) have no checks in this scanner.")
    else:
        print("No git repo detected — falling back to full scan.")
        files = []
        def raise_walk_error(exc: OSError) -> None:
            raise exc

        try:
            for root, dirs, names in os.walk(directory, onerror=raise_walk_error):
                dirs[:] = [name for name in dirs if not name.startswith(".") and name not in
                           ("node_modules", "dist", "build", "__pycache__")]
                files.extend(Path(root) / name for name in names)
        except OSError as exc:
            print(f"ERROR — scan incomplete: {exc}", file=sys.stderr)
            return 1

    try:
        findings, scanned_count = scan_files(files)
    except RuntimeError as exc:
        print(f"ERROR — scan incomplete: {exc}", file=sys.stderr)
        return 1

    blocks = [f for f in findings if f.severity == "BLOCK"]
    warns = [f for f in findings if f.severity == "WARN"]

    for f in findings:
        print(f"{f.severity} — {f.description} at line {f.line} in {f.file}")

    if not scanned_count:
        print("NOT CHECKED — no supported files were scanned.")
    elif not findings:
        print("PASS — no security issues found in the supported files scanned.")

    print(f"\n{scanned_count} files scanned, {len(findings)} issues found ({len(blocks)} BLOCK, {len(warns)} WARN)")

    return 1 if blocks else 0


if __name__ == "__main__":
    sys.exit(main())
