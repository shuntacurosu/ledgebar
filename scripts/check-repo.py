"""Fail if the repository tracks files that must not be published.

Usage:
    python scripts/check-repo.py          # check what is tracked now (and staged)
    python scripts/check-repo.py <rev>    # check a past commit, e.g. to prove a rule

Run by CI on every push. Each error says how to fix it.
"""

import re
import subprocess
import sys

OURS = "shuntacurosu"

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


def read(path: str, rev: str | None) -> str:
    if rev:
        return git("show", f"{rev}:{path}")
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def main() -> int:
    rev = sys.argv[1] if len(sys.argv) > 1 else None
    errors = []
    files = tracked(rev)
    for path in files:
        for pattern, message in RULES:
            if pattern.search(path):
                errors.append(message.format(path=path))
    # 本家のプラグインを examples/ にコピーしてしまう間違いを、作者タグで見つける
    for path in files:
        if path.startswith("examples/plugins/"):
            for author in re.findall(r"<xbar\.author\.github>([^<]+)<", read(path, rev)):
                if author.strip() != OURS:
                    errors.append(f"{path} is by {author.strip()} (xbar-plugins). Don't bundle other authors' plugins; "
                                  "link to them from the README instead.")
    for e in errors:
        print(f"error: {e}")
    print(f"check-repo: {len(files)} files, {len(errors)} errors" + (f" at {rev}" if rev else ""))
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
