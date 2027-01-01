"""Set only the Nucleus package version, leaving locked dependencies untouched."""

import re
import sys
import tomllib
from pathlib import Path


def stable(value):
    number = r"(0|[1-9][0-9]*)"
    match = re.fullmatch(rf"v?{number}\.{number}\.{number}", value)
    if not match or any(int(part) >= 2**64 for part in match.groups()):
        raise ValueError("Expected a stable release tag such as v1.2.3 or 1.2.3")
    return tuple(map(int, match.groups()))


def stamp(ref, *, nightly=False, sync=False):
    manifest = Path("Cargo.toml")
    lock = Path("Cargo.lock")
    package = tomllib.loads(manifest.read_text())["package"]
    current = package["version"]
    if nightly:
        sha = ref
        if not re.fullmatch("[0-9a-f]{40}", sha):
            raise ValueError("Invalid commit")
        version = f"{current}-nightly.g{sha[:12]}"
    else:
        target = stable(ref)
        version = current if sync and target < stable(current) else ref.removeprefix("v")

    name = re.escape(package["name"])
    pattern = rf'(?m)^(name = "{name}"\nversion = ")[^"]+"$'
    files = {}
    for path in (manifest, lock):
        text, count = re.subn(pattern, rf'\g<1>{version}"', path.read_text())
        if count != 1:
            raise ValueError(f"Expected one matching Nucleus package in {path}")
        files[path] = text
    for path, text in files.items():
        path.write_text(text)
    return version


if __name__ == "__main__":
    print(stamp(sys.argv[1], nightly="--nightly" in sys.argv, sync="--sync" in sys.argv))
