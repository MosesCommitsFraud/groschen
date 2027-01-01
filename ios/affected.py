#!/usr/bin/env python3
"""Says whether a change can reach the iPhone app: the CI starts its slow job for a Mac only then.
  ios/affected.py <before> <after>
Every pull request raises our own version in Cargo.toml, Cargo.lock and project.yml, which means nothing. Prints the
reasons to stderr and app=true or app=false to stdout."""
import re, subprocess, sys, tomllib

before, after = sys.argv[1:]
# what the core is built from, see `cargo tree -p groschen-mobile`, and what ios/project.yml takes from elsewhere
SOURCES = re.compile(r"(ios|crates/(mobile|client|model|link|samples)|crates/app/assets/fonts|\.cargo)/|rust-toolchain|\.github/workflows/ci-iphone\.yml$")
# only used by hand, on a Mac of our own
BY_HAND = {"ios/install.sh", "ios/release.sh", "ios/walk.py"}
COMPARED = {"Cargo.toml", "Cargo.lock", "ios/project.yml"}


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def manifest(commit):
    found = tomllib.loads(git("show", f"{commit}:Cargo.toml"))
    del found["workspace"]["package"]["version"]
    return found


def packages(commit):
    """What the core needs from others, directly or not. The server and the desktop app have many more."""
    every = {}
    for p in tomllib.loads(git("show", f"{commit}:Cargo.lock"))["package"]:
        every.setdefault(p["name"], []).append(p)
    found, open_ = {}, ["groschen-mobile"]
    while open_:
        # "name", or "name version" where there are several
        name, *version = open_.pop().split()
        for p in every[name]:
            if version and p["version"] != version[0] or (name, p["version"]) in found:
                continue
            found[name, p["version"]] = p.get("source"), p.get("checksum")
            open_ += p.get("dependencies", [])
    # without a source it is one of ours
    return {(*k, *v) for k, v in found.items() if v[0]}


def project(commit):
    return [line for line in git("show", f"{commit}:ios/project.yml").splitlines()
            if not re.match(r"\s*(MARKETING_VERSION|CURRENT_PROJECT_VERSION):", line)]


# without renames: what was moved away counts as well
files = set(git("diff", "--name-only", "--no-renames", before, after).splitlines())
reasons = sorted(f for f in files - BY_HAND - COMPARED if SOURCES.match(f))
for file, read in ("Cargo.toml", manifest), ("Cargo.lock", packages), ("ios/project.yml", project):
    if file in files and read(before) != read(after):
        reasons.append(f"{file}, more than our version")
print("\n".join(reasons) or "nothing that reaches the iPhone app", file=sys.stderr)
print(f"app={'true' if reasons else 'false'}")
