"""Publish the draft release that release.yml built, then check it and update the winget manifests.

Usage:
    python scripts/publish-release.py --notes notes.md            # version from Cargo.toml
    python scripts/publish-release.py --notes notes.md 0.1.3
"""

import argparse
import hashlib
import importlib.util
import json
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = "shuntacurosu/ledgebar"
ASSETS = ["ledgebar-setup.exe", "ledgebar.exe", "SHA256SUMS.txt", "THIRD-PARTY-NOTICES.md"]
REQUIRED_IN_NOTES = {
    "#code-signing-policy": "a link to the README's Code signing policy (SignPath requires it on the download page)",
    "xbar": "credit to xbar",
}


def manifests_module():
    spec = importlib.util.spec_from_file_location("package_manifests", HERE / "package-manifests.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def gh_json(*args: str):
    out = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8", check=True).stdout
    return json.loads(out)


def check_notes(notes: str) -> list[str]:
    errors = [f"release notes lack {why}" for needle, why in REQUIRED_IN_NOTES.items() if needle not in notes]
    return errors + check_repo_module().mentions_of_old_windows("release notes", notes)


def check_repo_module():
    spec = importlib.util.spec_from_file_location("check_repo", HERE / "check-repo.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def release_with_tag(releases: list[dict], tag: str) -> dict:
    # releases/tags/{tag} answers 404 for drafts, so find the draft in the list
    return next((r for r in releases if r["tag_name"] == tag), {"tag_name": tag, "draft": False, "assets": []})


def check_draft(release: dict) -> list[str]:
    errors = []
    if not release.get("draft"):
        errors.append(f"{release['tag_name']} is not a draft; release.yml makes the draft from a v* tag")
    names = {a["name"] for a in release.get("assets", [])}
    errors += [f"{release['tag_name']} lacks {n}" for n in ASSETS if n not in names]
    return errors


def check_published(release: dict, latest_tag: str) -> list[str]:
    errors = []
    if release.get("prerelease"):
        errors.append(f"{release['tag_name']} is a prerelease; releases/latest skips it and the README link 404s")
    if release.get("draft"):
        errors.append(f"{release['tag_name']} is still a draft")
    if latest_tag != release["tag_name"]:
        errors.append(f"releases/latest is {latest_tag}, not {release['tag_name']}")
    return errors


def check_downloads(tmp: Path) -> list[str]:
    base = f"https://github.com/{REPO}/releases/latest/download"
    for name in ASSETS:
        urllib.request.urlretrieve(f"{base}/{name}", tmp / name)
    expected = dict(reversed(line.split()) for line in (tmp / "SHA256SUMS.txt").read_text().splitlines() if line.strip())
    errors = []
    for name, sha in expected.items():
        actual = hashlib.sha256((tmp / name).read_bytes()).hexdigest()
        if actual != sha.lower():
            errors.append(f"{name}: downloaded {actual}, SHA256SUMS.txt says {sha}")
    return errors


def fail(errors: list[str]) -> None:
    if errors:
        for e in errors:
            print(f"error: {e}")
        sys.exit(1)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("version", nargs="?")
    ap.add_argument("--notes", required=True, type=Path)
    args = ap.parse_args()
    pm = manifests_module()
    version = (args.version or pm.cargo_version()).removeprefix("v")
    tag = f"v{version}"
    notes = args.notes.read_text(encoding="utf-8")

    fail(check_notes(notes))
    fail(check_draft(release_with_tag(gh_json("api", f"repos/{REPO}/releases?per_page=20"), tag)))
    subprocess.run(["gh", "release", "edit", tag, "--repo", REPO, "--notes-file", str(args.notes),
                    "--draft=false", "--prerelease=false", "--latest"], check=True)
    release = gh_json("api", f"repos/{REPO}/releases/tags/{tag}")
    fail(check_published(release, gh_json("api", f"repos/{REPO}/releases/latest")["tag_name"]))
    with tempfile.TemporaryDirectory() as tmp:
        fail(check_downloads(Path(tmp)))
    print(f"published {tag}; downloads match SHA256SUMS.txt")

    sha = pm.sha256_of(pm.installer_url(version))
    pm.winget(version, sha, pm.release_date(version))
    manifest_dir = HERE.parent / "packaging" / "winget" / "manifests" / "s" / "shuntacurosu" / "Ledgebar" / version
    subprocess.run(["winget", "validate", "--manifest", str(manifest_dir)], check=True)
    print(f"winget manifests written and validated: {manifest_dir.relative_to(HERE.parent)}")
    print("next: commit packaging/, push, and open the winget-pkgs PR from the maintainer's account")


if __name__ == "__main__":
    main()
