"""Set the version in Cargo.toml, the single source of the version, and refresh Cargo.lock."""

import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO = ROOT / "Cargo.toml"
SEMVER = re.compile(r"^\d+\.\d+\.\d+$")
USAGE = "usage: python scripts/bump-version.py X.Y.Z"


def set_package_version(text: str, version: str) -> str:
    out, in_package, done = [], False, False
    for line in text.splitlines(keepends=True):
        stripped = line.strip()
        if stripped.startswith("["):
            in_package = stripped == "[package]"
        if in_package and not done and re.match(r'version\s*=\s*"', stripped):
            line = re.sub(r'"[^"]*"', f'"{version}"', line, count=1)
            done = True
        out.append(line)
    if not done:
        raise ValueError("no version line in [package]")
    return "".join(out)


def assert_only_version_changed(before: str, after: str, version: str) -> None:
    old, new = tomllib.loads(before), tomllib.loads(after)
    if new["package"]["version"] != version:
        raise ValueError(f"[package].version is {new['package']['version']}, expected {version}")
    old["package"].pop("version")
    new["package"].pop("version")
    if old != new:
        changed = [k for k in set(old) | set(new) if old.get(k) != new.get(k)]
        raise ValueError(f"the edit also changed: {', '.join(sorted(changed))}")


def refresh_lockfile() -> None:
    subprocess.run(["cargo", "update", "--workspace", "--offline"], cwd=ROOT, check=True)


def main() -> int:
    if len(sys.argv) != 2 or not SEMVER.match(sys.argv[1].removeprefix("v")):
        sys.exit(USAGE)
    version = sys.argv[1].removeprefix("v")
    before = CARGO.read_text(encoding="utf-8")
    after = set_package_version(before, version)
    assert_only_version_changed(before, after, version)
    CARGO.write_text(after, encoding="utf-8")
    refresh_lockfile()
    print(f"Cargo.toml and Cargo.lock now at {version}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
