#!/usr/bin/env python3
"""Write THIRD_PARTY.md from what the app actually ships. Standard library only.

Rust crates: `cargo metadata --offline --locked` for each target an installer is built for,
following normal dependencies from the desktop package (build tools, test tools and compile-time
macros are left out). npm packages: the interface's runtime dependencies and what their runtime
code imports, with versions from app/node_modules. Licence texts are read from those sources.

Usage: python3 scripts/third_party.py [--node-modules DIR] [--check]
--check writes nothing and fails if THIRD_PARTY.md is out of date.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD_PARTY.md"
APP_PACKAGE = "deposittrail"
TARGETS = {
    "aarch64-apple-darwin": "Mac",
    "x86_64-apple-darwin": "Mac",
    "x86_64-pc-windows-msvc": "Windows",
}
PERMISSIVE = {
    "0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-1-Clause", "BSD-2-Clause",
    "BSD-3-Clause", "BSL-1.0", "CC0-1.0", "CDLA-Permissive-2.0", "ISC", "MIT", "MIT-0",
    "Unicode-3.0", "Unicode-DFS-2016", "Unlicense", "Zlib",
}
# Crates that read PDF files. There is no other PDF library: page pictures and text recognition
# come from the operating system.
PDF_CRATES = ("pdf-extract", "lopdf")
FONTS = (
    ("Instrument Sans", "app/src/assets/fonts/OFL-InstrumentSans.txt"),
    ("Fraunces", "app/src/assets/fonts/OFL-Fraunces.txt"),
)


def permissive(expression):
    """True when the SPDX expression can be satisfied using permissive licences only."""
    if not expression:
        return False
    tokens = re.findall(
        r"\(|\)|[^\s()]+(?:\s+WITH\s+[^\s()]+)?", expression.replace("/", " OR ")
    )

    def either():
        value = both()
        while tokens and tokens[0] == "OR":
            tokens.pop(0)
            value = both() or value
        return value

    def both():
        value = one()
        while tokens and tokens[0] == "AND":
            tokens.pop(0)
            value = one() and value
        return value

    def one():
        token = tokens.pop(0)
        if token != "(":
            return token in PERMISSIVE
        value = either()
        tokens.pop(0)
        return value

    return either()


def metadata(target):
    command = ["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
               "--filter-platform", target]
    run = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if run.returncode:
        sys.exit(f"cargo metadata failed:\n{run.stderr}")
    return json.loads(run.stdout)


def rust_crates():
    """{(name, version): {licence, platforms, dir}} for everything linked into the app."""
    found = {}
    for target, platform in TARGETS.items():
        data = metadata(target)
        packages = {p["id"]: p for p in data["packages"]}
        nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
        macros = {i for i, p in packages.items()
                  if any("proc-macro" in t["kind"] for t in p["targets"])}
        start = [i for i, p in packages.items() if p["name"] == APP_PACKAGE]
        if not start:
            sys.exit(f"no package named {APP_PACKAGE} in the workspace")
        seen, queue = set(start), list(start)
        while queue:
            for dep in nodes[queue.pop()]["deps"]:
                normal = any(k["kind"] is None for k in dep["dep_kinds"])
                if normal and dep["pkg"] not in seen and dep["pkg"] not in macros:
                    seen.add(dep["pkg"])
                    queue.append(dep["pkg"])
        for i in seen:
            p = packages[i]
            if p["source"] is None:  # this repository's own crates
                continue
            entry = found.setdefault((p["name"], p["version"]), {
                "licence": p["license"] or "",
                "platforms": set(),
                "dir": Path(p["manifest_path"]).parent,
            })
            entry["platforms"].add(platform)
    return found


def npm_packages(node_modules):
    """Runtime packages of the interface: {name: (version, licence)}."""
    manifest = json.loads((ROOT / "app/package.json").read_text(encoding="utf-8"))
    lock = json.loads((ROOT / "app/package-lock.json").read_text(encoding="utf-8"))["packages"]
    # Svelte is listed as a development tool, but its runtime is compiled into the interface.
    queue = sorted(set(manifest.get("dependencies", {})) | {"svelte"})
    found = {}
    while queue:
        name = queue.pop(0)
        if name in found:
            continue
        folder = node_modules / name
        if not (folder / "package.json").is_file():
            sys.exit(f"{folder} is missing; run npm ci in app/ or pass --node-modules")
        package = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        locked = lock.get(f"node_modules/{name}", {}).get("version")
        if locked != package["version"]:
            sys.exit(f"{name}: installed {package['version']} but package-lock.json has {locked}")
        found[name] = (package["version"], package.get("license", ""))
        if name == "svelte":
            queue.extend(sorted(svelte_runtime_imports(folder)))
        else:
            queue.extend(sorted(package.get("dependencies", {})))
    return found


def svelte_runtime_imports(svelte):
    """Other packages imported by the parts of Svelte that run in a browser."""
    source = svelte / "src"
    files = [source / "index-client.js"]
    for part in ("internal/client", "internal/shared", "internal/flags", "transition", "easing"):
        files.extend((source / part).rglob("*.js"))
    pattern = re.compile(r"^(?:import|export)\b[^;]*?\bfrom\s+'([^'./#][^']*)'", re.M)
    names = set()
    for file in files:
        if file.is_file():
            for module in pattern.findall(file.read_text(encoding="utf-8")):
                parts = module.split("/")
                names.add("/".join(parts[:2]) if module.startswith("@") else parts[0])
    names.discard("svelte")
    return names


def licence_files(folder):
    return sorted(f for f in folder.iterdir()
                  if f.is_file() and re.match(r"(?i)(licen[cs]e|copying|notice|unlicense)", f.name))


def fenced(text):
    return "```text\n" + text.replace("\r\n", "\n").strip("\n") + "\n```\n"


def document(node_modules):
    crates = rust_crates()
    npm = npm_packages(node_modules)
    flagged = [f"{name} {version} ({e['licence'] or 'no licence stated'})"
               for (name, version), e in sorted(crates.items()) if not permissive(e["licence"])]
    flagged += [f"{name} {version} ({licence or 'no licence stated'})"
                for name, (version, licence) in sorted(npm.items()) if not permissive(licence)]

    out = ["# Third-party software", "",
           "Generated by `python3 scripts/third_party.py`. Do not edit.", "",
           "DepositTrail itself is under the [MIT licence](LICENSE). This lists what is shipped "
           "inside the installers that was written by others. Tools used only to build or test "
           "are not listed. The system web view (WebKit on macOS, WebView2 on Windows), the "
           "system's PDF drawing and text recognition, and Ollama are not part of the app.", "",
           "## Licences that are not permissive", ""]
    if flagged:
        out += ["These allow use in this app but put conditions on changes to their own files, "
                "or need a closer look:", ""]
        out += [f"- {item}" for item in flagged]
    else:
        out.append("None.")

    out += ["", f"## Rust crates ({len(crates)})", "",
            "| Crate | Version | Licence | Ships on |", "|---|---|---|---|"]
    for (name, version), e in sorted(crates.items()):
        on = " and ".join(p for p in ("Mac", "Windows") if p in e["platforms"])
        out.append(f"| {name} | {version} | {e['licence'] or 'not stated'} | {on} |")

    out += ["", f"## npm packages in the interface ({len(npm)})", "",
            "| Package | Version | Licence |", "|---|---|---|"]
    out += [f"| {n} | {v} | {lic} |" for n, (v, lic) in sorted(npm.items())]

    out += ["", "## SQLite", "",
            "The app is built with the copy of SQLite inside the `libsqlite3-sys` crate. SQLite "
            "is in the public domain: <https://www.sqlite.org/copyright.html>. The crate that "
            "wraps it is listed above.", "", "## Fonts", ""]
    for name, path in FONTS:
        out += [f"### {name}", "", "SIL Open Font Licence 1.1.", "",
                fenced((ROOT / path).read_text(encoding="utf-8"))]

    out += ["## PDF reading", "",
            "PDF text is read by the crates below. Page pictures and text recognition of scanned "
            "pages use the operating system.", ""]
    for wanted in PDF_CRATES:
        matches = [(k, e) for k, e in sorted(crates.items()) if k[0] == wanted]
        if not matches:
            sys.exit(f"{wanted} is no longer shipped; update PDF_CRATES")
        for (name, version), e in matches:
            out += [f"### {name} {version}", "", f"{e['licence']}.", ""]
            files = licence_files(e["dir"])
            if not files:
                authors = e["dir"] / "Cargo.toml"
                out += [f"The published crate carries no licence file. It declares {e['licence']} "
                        f"in its manifest ({authors.name}).", ""]
            for file in files:
                out += [fenced(file.read_text(encoding="utf-8", errors="replace"))]
    return "\n".join(out).rstrip("\n") + "\n", flagged


def main(args):
    check = "--check" in args
    node_modules = ROOT / "app/node_modules"
    if "--node-modules" in args:
        node_modules = Path(args[args.index("--node-modules") + 1]).expanduser()
    text, flagged = document(node_modules)
    for item in flagged:
        print(f"not permissive: {item}")
    if check:
        if not OUT.is_file() or OUT.read_text(encoding="utf-8") != text:
            sys.exit("THIRD_PARTY.md is out of date; run python3 scripts/third_party.py")
        print("THIRD_PARTY.md is up to date")
    else:
        OUT.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main(sys.argv[1:])
