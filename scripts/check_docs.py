#!/usr/bin/env python3
"""Fail when the documents fall behind the code. Standard library only.

- every operation in the engine's registry has a row in docs/API.md, and no row is left over;
- every table and view made by the migrations has a row in docs/SCHEMA.md naming each column;
- every relative link and picture in every Markdown file points at something that exists;
- every file named as proof in docs/FEATURES.md exists.

Usage: python3 scripts/check_docs.py
"""

import re
import sqlite3
import subprocess
import sys
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
OPS = ROOT / "crates/dt-core/src/api/ops/mod.rs"
MIGRATIONS = ROOT / "crates/dt-core/migrations"
problems = []


def read(path):
    return path.read_text(encoding="utf-8")


def operations():
    block = re.search(r"^ops! \{$(.*?)^\}$", read(OPS), re.M | re.S)
    if not block:
        sys.exit(f"cannot find the ops! list in {OPS}")
    return set(re.findall(r"^\s*(\w+)\s*=>", block.group(1), re.M))


def table_rows(path):
    """{name: rest of the line} for table rows that start with a `name` in the first cell."""
    return dict(re.findall(r"^\|\s*`(\w+)`[^|]*\|(.*)$", read(path), re.M))


def check_api():
    path = ROOT / "docs/API.md"
    rows = dict(re.findall(r"^\|\s*`(\w+)`\s*\|(.*)$", read(path), re.M))
    ops = operations()
    for name in sorted(ops - rows.keys()):
        problems.append(f"docs/API.md: operation `{name}` is not listed")
    for name in sorted(rows.keys() - ops):
        problems.append(f"docs/API.md: `{name}` is listed but the engine has no such operation")
    return len(ops)


def schema():
    """{table or view: columns} after running every migration in order."""
    db = sqlite3.connect(":memory:")
    db.execute(
        "CREATE TABLE schema_migrations "
        "(version INTEGER, name TEXT, checksum TEXT, applied_at TEXT)"
    )
    for file in sorted(MIGRATIONS.glob("[0-9]*.sql")):
        db.executescript(read(file))
    names = db.execute(
        "SELECT name, sql FROM sqlite_master WHERE type IN ('table','view') "
        "AND name NOT LIKE 'sqlite_%'"
    ).fetchall()
    virtual = [n for n, sql in names if sql and sql.startswith("CREATE VIRTUAL TABLE")]
    found = {}
    for name, _ in names:
        if any(name.startswith(v + "_") for v in virtual):  # full-text index internals
            continue
        found[name] = [r[1] for r in db.execute(f'PRAGMA table_info("{name}")')]
    return found


def check_schema():
    path = ROOT / "docs/SCHEMA.md"
    rows = table_rows(path)
    tables = schema()
    for name, columns in sorted(tables.items()):
        if name not in rows:
            problems.append(f"docs/SCHEMA.md: table or view `{name}` is not listed")
            continue
        words = set(re.findall(r"\w+", rows[name]))
        # `id` and `business_id` are on nearly every table; the document says so once.
        missing = [c for c in columns if c not in words and c not in ("id", "business_id")]
        if missing:
            problems.append(f"docs/SCHEMA.md: `{name}` lacks {', '.join(missing)}")
    return len(tables)


def markdown_files():
    run = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.md"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    # site/content is written for the built website, whose links are between pages, not files.
    return [ROOT / name for name in run.stdout.split("\0")
            if name and not name.startswith("site/content/") and (ROOT / name).is_file()]


def check_links():
    count = 0
    for file in markdown_files():
        text = re.sub(r"^(```|~~~).*?^\1\s*$", "", read(file), flags=re.M | re.S)
        text = re.sub(r"`[^`\n]*`", "", text)
        targets = re.findall(r"\]\(\s*<?([^)<>\s]+)>?(?:\s+\"[^\"]*\")?\s*\)", text)
        targets += re.findall(r"\b(?:src|srcset|href)=\"([^\"\s]+)", text)
        targets += re.findall(r"^\[[^\]]+\]:\s*(\S+)", text, re.M)
        for target in targets:
            if re.match(r"[a-z][a-z0-9+.-]*:|#|//", target, re.I):
                continue
            count += 1
            path = unquote(target.split("#")[0].split("?")[0])
            base = ROOT if path.startswith("/") else file.parent
            if not (base / path.lstrip("/")).exists():
                problems.append(f"{file.relative_to(ROOT).as_posix()}: broken link {target}")
    return count


def check_proofs():
    path = ROOT / "docs/FEATURES.md"
    if not path.is_file():
        problems.append("docs/FEATURES.md is missing")
        return 0
    names = re.findall(r"`((?:app|crates|docs|scripts|sample-data|site|\.github)/[^`\s:]+)`", read(path))
    for name in names:
        if not (ROOT / name).exists():
            problems.append(f"docs/FEATURES.md: names `{name}`, which does not exist")
    return len(names)


def main():
    ops, tables, links, proofs = check_api(), check_schema(), check_links(), check_proofs()
    if problems:
        print("\n".join(problems))
        sys.exit(f"{len(problems)} problems")
    print(f"documents agree with the code: {ops} operations, {tables} tables and views, "
          f"{links} links, {proofs} named files")


if __name__ == "__main__":
    main()
