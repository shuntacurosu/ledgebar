"""Fail if the repository tracks files that must not be published.

Usage:
    python scripts/check-repo.py          # check what is tracked now (and staged)
    python scripts/check-repo.py <rev>    # check a past commit, e.g. to prove a rule

With target/release/ledgebar.exe built, it also checks the README's "about N KB" against it,
and that it doesn't need the VC++ runtime DLLs.
"""

import hashlib
import os
import re
import subprocess
import sys

OURS = "shuntacurosu"
DEMO = "docs/demo.gif"
DEMO_HASH = "docs/demo.gif.sha256"
EXE = "target/release/ledgebar.exe"
TEXT_SUFFIXES = (".md", ".rs", ".toml", ".yaml", ".yml", ".py", ".iss", ".ps1", ".txt", ".json")
OLD_WINDOWS = re.compile(r"\bwin(?:dows)?[\s_-]*10\b|\b10\s*[/|]\s*11\b", re.IGNORECASE)
SIZE_TOLERANCE = 0.05

RULES = [
    (re.compile(r"(^|/)__pycache__/|\.pyc$"),
     "Python cache is tracked. Run `git rm -r --cached {path}`; .gitignore already ignores it."),
    (re.compile(r"\.stackdump$"),
     "A crash dump is tracked. Run `git rm --cached {path}`; .gitignore already ignores it."),
    (re.compile(r"^plugins/"),
     "{path} is in plugins/, the personal development folder. Put bundled examples in examples/plugins/; "
     "never commit plugins from xbar-plugins, they belong to their authors."),
    (re.compile(r"^target/"),
     "Build output is tracked. Run `git rm -r --cached target`."),
]


def git(*args: str) -> str:
    return subprocess.run(["git", *args], capture_output=True, text=True, encoding="utf-8", check=True).stdout


def tracked(rev: str | None) -> list[str]:
    if rev:
        return git("ls-tree", "-r", "--name-only", rev).splitlines()
    return git("ls-files", "--cached").splitlines()


def read_bytes(path: str, rev: str | None) -> bytes:
    if rev:
        return subprocess.run(["git", "show", f"{rev}:{path}"], capture_output=True, check=True).stdout
    with open(path, "rb") as f:
        return f.read()


def read(path: str, rev: str | None) -> str:
    return read_bytes(path, rev).decode("utf-8", errors="replace")


def forbidden_paths(files: list[str]) -> list[str]:
    return [message.format(path=path) for path in files for pattern, message in RULES if pattern.search(path)]


def foreign_examples(files: list[str], rev: str | None) -> list[str]:
    errors = []
    for path in files:
        if path.startswith("examples/plugins/"):
            for author in re.findall(r"<xbar\.author\.github>([^<]+)<", read(path, rev)):
                if author.strip() != OURS:
                    errors.append(f"{path} is by {author.strip()} (xbar-plugins). Don't bundle other authors' plugins; "
                                  "link to them from the README instead.")
    return errors


def demo_not_from_script(files: list[str], rev: str | None) -> list[str]:
    if DEMO not in files:
        return []
    fix = f"Regenerate it with `python scripts/record-demo.py`, which also writes {DEMO_HASH}."
    if DEMO_HASH not in files:
        return [f"{DEMO} has no {DEMO_HASH}, so it wasn't made by scripts/record-demo.py. {fix}"]
    actual = hashlib.sha256(read_bytes(DEMO, rev)).hexdigest()
    if read(DEMO_HASH, rev).strip() != actual:
        return [f"{DEMO} doesn't match {DEMO_HASH}: it was edited or captured by hand. {fix}"]
    return []


def mentions_of_old_windows(path: str, text: str) -> list[str]:
    return [f"{path}:{n}: Ledgebar supports Windows 11 only; drop the mention of older Windows: {line.strip()[:80]}"
            for n, line in enumerate(text.splitlines(), 1) if OLD_WINDOWS.search(line)]


def windows_11_only(files: list[str], rev: str | None) -> list[str]:
    return [e for path in files if path.endswith(TEXT_SUFFIXES) for e in mentions_of_old_windows(path, read(path, rev))]


def stale_size_claims(readme: str, exe_bytes: int) -> list[str]:
    actual_kb = exe_bytes / 1000
    return [f"README says the exe is about {kb} KB, but {EXE} is {actual_kb:.0f} KB. Update the README."
            for kb in map(int, re.findall(r"about (\d+) KB", readme))
            if abs(kb - actual_kb) > actual_kb * SIZE_TOLERANCE]


def dynamic_crt_imports(exe: bytes) -> list[str]:
    lowered = exe.lower()
    return [f"{EXE} loads {dll} at run time. A clean Windows (winget's validation VM, Windows Sandbox) may not have it, "
            "so the exe wouldn't start. Keep -C target-feature=+crt-static in .cargo/config.toml."
            for dll in ("vcruntime140", "api-ms-win-crt-") if dll.encode() in lowered]


def built_exe_imports(rev: str | None) -> list[str]:
    if rev or not os.path.exists(EXE):
        return []
    return dynamic_crt_imports(read_bytes(EXE, None))


def built_exe_size_claims(rev: str | None) -> list[str]:
    if rev or not os.path.exists(EXE):
        return []
    return stale_size_claims(read("README.md", None), os.path.getsize(EXE))


def main() -> int:
    rev = sys.argv[1] if len(sys.argv) > 1 else None
    files = tracked(rev)
    errors = (forbidden_paths(files) + foreign_examples(files, rev) + demo_not_from_script(files, rev)
              + built_exe_size_claims(rev) + built_exe_imports(rev) + windows_11_only(files, rev))
    for e in errors:
        print(f"error: {e}")
    print(f"check-repo: {len(files)} files, {len(errors)} errors" + (f" at {rev}" if rev else ""))
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
