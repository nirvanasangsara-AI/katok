#!/usr/bin/env python3
"""Scan the working tree for credential material and home-directory paths.

This is the CI gate. It checks the files that would be published, not older
git history. History findings stay a manual review item.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKIP_DIRS = {".git", "target", ".fastembed_cache", "node_modules", ".venv", "venv"}
SKIP_SUFFIXES = {
    ".mp4",
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".webp",
    ".wasm",
    ".sqlite",
    ".db",
    ".zip",
    ".gz",
}
PATTERNS = {
    "private-key": re.compile(
        r"-----BEGIN (?:RSA |OPENSSH |EC |DSA |PGP )?PRIVATE KEY-----"
    ),
    "github-token": re.compile(
        r"\b(?:ghp_|gho_|ghu_|ghs_|ghr_|github_pat_)[A-Za-z0-9_]{20,}\b"
    ),
    "aws-access-key": re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    "slack-token": re.compile(r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"),
    "google-api-key": re.compile(r"\bAIza[0-9A-Za-z\-_]{35}\b"),
    "huggingface-token": re.compile(r"\bhf_[A-Za-z0-9]{20,}\b"),
    "npm-token": re.compile(r"\bnpm_[A-Za-z0-9]{20,}\b"),
    "crates-io-token": re.compile(r"\bcio[A-Za-z0-9]{20,}\b"),
    # Cargo credentials use a bare `token = "..."` field. `access_token` is
    # already covered; `\btoken\b` does not match inside `seen_token`.
    "assigned-secret": re.compile(
        r"""(?i)\b(?:api[_-]?key|secret|password|passwd|access[_-]?token|token)\b\s*[:=]\s*['"]([A-Za-z0-9+/=_\-]{16,})['"]"""
    ),
    "home-path": re.compile(
        r"/Users/(?!example\b|me\b|user\b|username\b|yourname\b)[A-Za-z0-9._-]+/"
    ),
}
PLACEHOLDER = re.compile(
    r"(?i)^(example|changeme|redacted|placeholder|your[-_]|dummy|synthetic)"
)


def iter_files(root: Path):
    for path in root.rglob("*"):
        if not path.is_file():
            continue
        if any(part in SKIP_DIRS for part in path.parts):
            continue
        if path.suffix.lower() in SKIP_SUFFIXES:
            continue
        yield path


def line_allowed(kind: str, line: str, match: str) -> bool:
    if "secrets.CARGO_REGISTRY_TOKEN" in line or "${{ secrets." in line:
        return True
    if kind == "assigned-secret" and PLACEHOLDER.match(match):
        return True
    return False


def main() -> int:
    findings: list[str] = []
    for path in iter_files(ROOT):
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        relative = path.relative_to(ROOT)
        for number, line in enumerate(text.splitlines(), start=1):
            for kind, pattern in PATTERNS.items():
                for match in pattern.finditer(line):
                    value = match.group(1) if match.lastindex else match.group(0)
                    if line_allowed(kind, line, value):
                        continue
                    findings.append(f"{relative}:{number}: {kind}")
    if findings:
        print("secret scan failed:")
        for finding in findings:
            print(f"  {finding}")
        return 1
    print("ok: secret scan")
    return 0


if __name__ == "__main__":
    sys.exit(main())
