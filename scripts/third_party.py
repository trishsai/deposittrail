#!/usr/bin/env python3
"""Write THIRD_PARTY.md and the license texts from what the app actually ships.
Standard library only.

Rust crates: `cargo metadata --offline --locked` for each target an installer is built for,
following normal dependencies from the desktop package (build tools, test tools and compile-time
macros are left out). npm packages: the interface's runtime dependencies and what their runtime
code imports, with versions from app/node_modules. License texts are read from those sources.

Usage: python3 scripts/third_party.py [--node-modules DIR] [--check]
The texts go to app/src-tauri/resources/THIRD_PARTY_LICENSES.txt, which the installers carry
and the app embeds. --check writes nothing and fails if either file is out of date.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD_PARTY.md"
TEXTS = ROOT / "app/src-tauri/resources/THIRD_PARTY_LICENSES.txt"
TEXTS_LIMIT = 1_500_000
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
    """True when the SPDX expression can be satisfied using permissive licenses only."""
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
    """{(name, version): {license, platforms, dir}} for everything linked into the app."""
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
                "license": p["license"] or "",
                "platforms": set(),
                "dir": Path(p["manifest_path"]).parent,
                "license_file": p["license_file"],
                "authors": p["authors"],
            })
            entry["platforms"].add(platform)
    return found


def npm_packages(node_modules):
    """Runtime packages of the interface: {name: (version, license)}."""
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


def license_files(folder):
    return sorted(f for f in folder.iterdir()
                  if f.is_file() and re.match(r"(?i)(licen[cs]e|copying|notice|unlicense|copyright)", f.name))


def fenced(text):
    return "```text\n" + text.replace("\r\n", "\n").strip("\n") + "\n```\n"


# The standard texts, for packages that publish no file of their own.
STANDARD = {
    "MIT": """MIT License

Copyright (c) the package's authors

Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.""",
    "BSD-3-Clause": """BSD 3-Clause License

Copyright (c) the package's authors

Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of
   conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of
   conditions and the following disclaimer in the documentation and/or other materials provided
   with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to
   endorse or promote products derived from this software without specific prior written
   permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY
AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR
OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.""",
}


def read_text(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").split("\n")).strip("\n")


def standard_licenses(expression):
    """The licenses to quote for a package without a file: all of an AND, one of an OR."""
    names = re.findall(r"[A-Za-z0-9.+-]+", expression.replace("/", " OR "))
    ids = [n for n in names if n not in ("OR", "AND", "WITH")]
    if " AND " in expression:
        return ids
    known = [n for n in ("MIT", "BSD-3-Clause", "MPL-2.0") if n in ids]
    return known[:1] or ids[:1]


def license_texts(crates, npm, node_modules):
    """Every notice and license text once, with the packages that use it."""
    packages = [(f"{name} {version}", e["dir"], e["license"], e["license_file"], e["authors"])
                for (name, version), e in sorted(crates.items())]
    for name, (version, license) in sorted(npm.items()):
        packages.append((f"{name} {version}", node_modules / name, license, None, []))

    standard = dict(STANDARD)
    groups, without = {}, []

    def add(text, label):
        key = " ".join(text.split())
        groups.setdefault(key, (text, []))[1].append(label)

    for label, folder, license, named, authors in packages:
        files = license_files(folder)
        if named and (folder / named).is_file() and folder / named not in files:
            files.append(folder / named)
        if not files:
            without.append((label, license, authors))
        for file in files:
            text = read_text(file)
            add(text, f"{label} ({file.name})")
            if license == "MPL-2.0" and text.startswith("Mozilla Public License"):
                standard.setdefault("MPL-2.0", text)

    for label, license, authors in without:
        by = ", ".join(a for a in (re.sub(r"\s*<[^>]*>", "", x) for x in authors) if a)
        note = f"publishes no license file; standard text of its declared license, {license}"
        for name in standard_licenses(license):
            if name not in standard:
                sys.exit(f"{label}: no file and no standard text for {name}")
            add(standard[name], f"{label} ({note}{'; authors: ' + by if by else ''})")

    for name, path in FONTS:
        add(read_text(ROOT / path), f"{name} font ({Path(path).name})")

    rule = "=" * 78
    out = ["Licenses of the software and fonts inside DepositTrail", "",
           "Generated by scripts/third_party.py. Each text appears once, under the names that "
           "use it.", "SQLite, built in through libsqlite3-sys, is in the public domain.", ""]
    for text, names in sorted(groups.values(), key=lambda g: (g[1][0].lower(), g[0])):
        out += [rule, "Used by:", *(f"  {n}" for n in names), rule, "", text, ""]
    result = "\n".join(out)
    if len(result.encode("utf-8")) >= TEXTS_LIMIT:
        sys.exit(f"the license texts are over {TEXTS_LIMIT} bytes")
    return result


def document(node_modules):
    crates = rust_crates()
    npm = npm_packages(node_modules)
    flagged = [f"{name} {version} ({e['license'] or 'no license stated'})"
               for (name, version), e in sorted(crates.items()) if not permissive(e["license"])]
    flagged += [f"{name} {version} ({license or 'no license stated'})"
                for name, (version, license) in sorted(npm.items()) if not permissive(license)]

    out = ["# Third-party software", "",
           "Generated by `python3 scripts/third_party.py`. Do not edit.", "",
           "DepositTrail itself is under the [MIT license](LICENSE). This lists what is shipped "
           "inside the installers that was written by others. Tools used only to build or test "
           "are not listed. The system web view (WebKit on macOS, WebView2 on Windows), the "
           "system's PDF drawing and text recognition, and Ollama are not part of the app.", "",
           "## Licenses that are not permissive", ""]
    if flagged:
        out += ["These allow use in this app but put conditions on changes to their own files, "
                "or need a closer look:", ""]
        out += [f"- {item}" for item in flagged]
    else:
        out.append("None.")

    out += ["", f"## Rust crates ({len(crates)})", "",
            "| Crate | Version | License | Ships on |", "|---|---|---|---|"]
    for (name, version), e in sorted(crates.items()):
        on = " and ".join(p for p in ("Mac", "Windows") if p in e["platforms"])
        out.append(f"| {name} | {version} | {e['license'] or 'not stated'} | {on} |")

    out += ["", f"## npm packages in the interface ({len(npm)})", "",
            "| Package | Version | License |", "|---|---|---|"]
    out += [f"| {n} | {v} | {lic} |" for n, (v, lic) in sorted(npm.items())]

    out += ["", "## SQLite", "",
            "The app is built with the copy of SQLite inside the `libsqlite3-sys` crate. SQLite "
            "is in the public domain: <https://www.sqlite.org/copyright.html>. The crate that "
            "wraps it is listed above.", "", "## Fonts", ""]
    for name, path in FONTS:
        out += [f"### {name}", "", "SIL Open Font License 1.1.", "",
                fenced((ROOT / path).read_text(encoding="utf-8"))]

    out += ["## PDF reading", "",
            "PDF text is read by the crates below. Page pictures and text recognition of scanned "
            "pages use the operating system.", ""]
    for wanted in PDF_CRATES:
        matches = [(k, e) for k, e in sorted(crates.items()) if k[0] == wanted]
        if not matches:
            sys.exit(f"{wanted} is no longer shipped; update PDF_CRATES")
        for (name, version), e in matches:
            out += [f"### {name} {version}", "", f"{e['license']}.", ""]
            files = license_files(e["dir"])
            if not files:
                authors = e["dir"] / "Cargo.toml"
                out += [f"The published crate carries no license file. It declares {e['license']} "
                        f"in its manifest ({authors.name}).", ""]
            for file in files:
                out += [fenced(file.read_text(encoding="utf-8", errors="replace"))]
    return ("\n".join(out).rstrip("\n") + "\n",
            license_texts(crates, npm, node_modules), flagged)


def main(args):
    check = "--check" in args
    node_modules = ROOT / "app/node_modules"
    if "--node-modules" in args:
        node_modules = Path(args[args.index("--node-modules") + 1]).expanduser()
    text, texts, flagged = document(node_modules)
    for item in flagged:
        print(f"not permissive: {item}")
    for path, content in ((OUT, text), (TEXTS, texts)):
        name = path.relative_to(ROOT)
        if check:
            if not path.is_file() or path.read_text(encoding="utf-8") != content:
                sys.exit(f"{name} is out of date; run python3 scripts/third_party.py")
            print(f"{name} is up to date")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8", newline="\n")
            print(f"wrote {name}")


if __name__ == "__main__":
    main(sys.argv[1:])
