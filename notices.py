"""
Writes the notices of what wgpu-native's libraries for the given targets hold:
wgpu-native's licence, webgpu.h's, and the licence texts of every Rust crate
compiled into them, with each crate's authors and its NOTICE or COPYRIGHT
files. It is UTF-8 plain text, packed into the release zips as NOTICES.txt.

    python3 notices.py [-o FILE] TARGET...

Several targets give one file for all of them, for a zip that joins several
builds. cargo-about, configured by about.toml, finds the crates and their
licence files. This fails when a crate under `cargo tree --target -e normal`
has no licence entry, when a crate's licence is not one about.toml accepts,
and when one of about.toml's clarifications no longer applies.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tomllib

ROOT = os.path.dirname(os.path.abspath(__file__))
RULE = "-" * 72
# Files a crate ships beside its licences that ask to be passed on with it.
NOTICE_FILE = re.compile(r"^(NOTICE|COPYRIGHT)([.-].*)?$", re.IGNORECASE)


def run(args):
    # Its errors and warnings go to stderr as they are.
    result = subprocess.run(args, cwd=ROOT, stdout=subprocess.PIPE, encoding="utf-8")
    if result.returncode != 0:
        sys.exit(f"notices.py: {' '.join(args)} failed")
    return result.stdout


def tree(targets):
    """The (name, version) of each crate in the targets' normal dependency tree."""
    args = ["cargo", "tree", "--locked", "--edges", "normal", "--prefix", "none", "--format", "{p}"]
    for target in targets:
        args += ["--target", target]
    crates = set()
    # Several targets give a tree each, with a blank line between.
    for line in filter(None, run(args).splitlines()):
        name, version = line.split()[:2]
        crates.add((name, version.removeprefix("v")))
    return crates


def licences(targets):
    """cargo-about's licences for the targets, as its JSON output gives them."""
    args = ["cargo", "about", "generate", "--format", "json", "--fail", "--locked"]
    args += ["--config", os.path.join(ROOT, "about.toml")]
    for target in targets:
        args += ["--target", target]
    return json.loads(run(args))


def text(content):
    content = content.replace("\r\n", "\n").strip("\n")
    return "\n".join(line.rstrip() for line in content.split("\n")) + "\n"


def read(path):
    with open(path, encoding="utf-8") as f:
        return text(f.read())


def crate_line(package):
    line = f"{package['name']} {package['version']}"
    authors = [re.sub(r"\s*<[^>]*>", "", a) for a in package.get("authors") or []]
    if authors:
        line += ", by " + ", ".join(authors)
    if package.get("repository"):
        line += f" ({package['repository']})"
    return line


def notice_files(package):
    crate_dir = os.path.dirname(package["manifest_path"])
    return [
        (name, read(os.path.join(crate_dir, name)))
        for name in sorted(os.listdir(crate_dir))
        if NOTICE_FILE.match(name) and os.path.isfile(os.path.join(crate_dir, name))
    ]


def check(about, expected, clarified):
    """Fails unless every crate in the tree has a licence entry, and every
    clarified crate's licence comes from its clarified files."""
    listed = {(c["package"]["name"], c["package"]["version"]) for c in about["crates"]}
    licensed = set()
    from_files = set()
    for licence in about["licenses"]:
        for use in licence["used_by"]:
            crate = (use["crate"]["name"], use["crate"]["version"])
            licensed.add(crate)
            if licence.get("source_path"):
                from_files.add(crate)
    problems = [f"{n} {v} is in cargo tree but has no licence entry" for n, v in sorted(expected - licensed)]
    problems += [f"{n} {v} is not in cargo tree but cargo-about lists it" for n, v in sorted(listed - expected)]
    problems += [
        f"{n} {v}: about.toml's clarification no longer applies (see cargo-about's warning)"
        for n, v in sorted(expected - from_files)
        if n in clarified
    ]
    if problems:
        sys.exit("notices.py:\n  " + "\n  ".join(problems))


def notices(targets):
    with open(os.path.join(ROOT, "about.toml"), "rb") as f:
        clarified = {name for name, value in tomllib.load(f).items() if isinstance(value, dict) and "clarify" in value}
    about = licences(targets)
    check(about, tree(targets), clarified)

    root = os.path.join(ROOT, "Cargo.toml")
    out = [
        f"wgpu-native for {', '.join(targets)}: the licences of wgpu-native, of webgpu.h"
        " and of each Rust crate compiled into its libraries.\n",
        f"{RULE}\n\nwgpu-native (https://github.com/gfx-rs/wgpu-native), at your option under"
        " the MIT licence (LICENSE.MIT) or the Apache License 2.0 (LICENSE.APACHE):\n",
        read(os.path.join(ROOT, "LICENSE.MIT")),
        read(os.path.join(ROOT, "LICENSE.APACHE")),
        f"{RULE}\n\nwebgpu.h (https://github.com/webgpu-native/webgpu-headers), LICENSE:\n",
        read(os.path.join(ROOT, "ffi", "webgpu-headers", "LICENSE")),
    ]

    # cargo-about gives one entry per distinct licence text, with its crates.
    entries = []
    for licence in about["licenses"]:
        packages = {}
        for use in licence["used_by"]:
            package = use["crate"]
            if not os.path.samefile(package["manifest_path"], root):
                packages[package["id"]] = package
        if packages:
            ordered = sorted(packages.values(), key=lambda p: (p["name"], p["version"]))
            entries.append((licence, ordered))
    entries.sort(key=lambda e: (e[0]["name"], e[1][0]["name"], e[1][0]["version"]))

    for licence, packages in entries:
        out.append(f"{RULE}\n\n{licence['name']}, the licence of:\n")
        out.append("".join(f"- {crate_line(p)}\n" for p in packages))
        out.append(text(licence["text"]))
        for package in packages:
            for name, content in notice_files(package):
                out.append(f"{package['name']} {package['version']}, {name}:\n")
                out.append(content)
    return "\n".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.strip().splitlines()[0])
    parser.add_argument("targets", nargs="+", metavar="TARGET", help="Rust target triple")
    parser.add_argument("-o", "--output", help="the file to write, else stdout")
    args = parser.parse_args()
    content = notices(args.targets)
    if args.output:
        os.makedirs(os.path.dirname(os.path.abspath(args.output)), exist_ok=True)
        with open(args.output, "w", encoding="utf-8", newline="\n") as f:
            f.write(content)
    else:
        sys.stdout.buffer.write(content.encode("utf-8"))


if __name__ == "__main__":
    main()
