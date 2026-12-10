"""Set the version in Cargo.toml (the single source of the version) and refresh Cargo.lock.

Usage:
    python scripts/bump-version.py 0.1.3

Edits only the `version` line inside `[package]`, then parses the file again and refuses to
write if anything else changed. A regex replace of "0.1.1" once also rewrote the windows
crate's "0.101" and broke the build.
"""

import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO = ROOT / "Cargo.toml"
SEMVER = re.compile(r"^\d+\.\d+\.\d+$")


def set_package_version(text: str, version: str) -> str:
    """Return text with [package].version replaced. Touches no other table."""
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


def verify(before: str, after: str, version: str) -> None:
    """Raise if the edit changed anything except [package].version."""
    old, new = tomllib.loads(before), tomllib.loads(after)
    if new["package"]["version"] != version:
        raise ValueError(f"[package].version is {new['package']['version']}, expected {version}")
    old["package"].pop("version")
    new["package"].pop("version")
    if old != new:
        changed = [k for k in set(old) | set(new) if old.get(k) != new.get(k)]
        raise ValueError(f"the edit also changed: {', '.join(sorted(changed))}")


def main() -> int:
    if len(sys.argv) != 2 or not SEMVER.match(sys.argv[1].removeprefix("v")):
        sys.exit(__doc__)
    version = sys.argv[1].removeprefix("v")
    before = CARGO.read_text(encoding="utf-8")
    after = set_package_version(before, version)
    verify(before, after, version)
    CARGO.write_text(after, encoding="utf-8")
    # Cargo.lock の自分の項目も更新する。CI は --locked なので、ずれていると落ちる
    subprocess.run(["cargo", "update", "--workspace", "--offline"], cwd=ROOT, check=True)
    print(f"Cargo.toml and Cargo.lock now at {version}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
