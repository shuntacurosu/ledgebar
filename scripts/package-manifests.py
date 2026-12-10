"""Generate the Scoop and winget manifests for a published release.

Usage:
    python scripts/package-manifests.py 0.1.1

Downloads ledgebar.exe from the GitHub release v<version> and hashes it, then writes:
    bucket/ledgebar.json                                        Scoop (this repo is the bucket)
    packaging/winget/manifests/s/shuntacurosu/Ledgebar/<ver>/   winget (copy to microsoft/winget-pkgs)

The hash comes from the published asset, not from a local build. A local rebuild isn't byte-identical,
and package managers reject a hash that doesn't match the download.
"""

import hashlib
import json
import subprocess
import sys
import urllib.request
from datetime import date
from pathlib import Path

REPO = "shuntacurosu/ledgebar"
ROOT = Path(__file__).resolve().parent.parent
DESCRIPTION = "Put any script's output on your Windows taskbar. Runs xbar plugins on Windows 10/11."
WINGET_ID = "shuntacurosu.Ledgebar"
MANIFEST_VERSION = "1.12.0"


def asset_url(version: str) -> str:
    return f"https://github.com/{REPO}/releases/download/v{version}/ledgebar.exe"


def sha256_of(url: str) -> str:
    h = hashlib.sha256()
    with urllib.request.urlopen(url) as r:
        for chunk in iter(lambda: r.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def release_date(version: str) -> str:
    try:
        out = subprocess.run(["gh", "api", f"repos/{REPO}/releases/tags/v{version}", "--jq", ".published_at"],
                             capture_output=True, text=True, check=True).stdout.strip()
        return out[:10]
    except (OSError, subprocess.CalledProcessError):
        return date.today().isoformat()


def scoop(version: str, sha: str) -> None:
    manifest = {
        "version": version,
        "description": DESCRIPTION,
        "homepage": f"https://github.com/{REPO}",
        "license": "MIT",
        "architecture": {"64bit": {"url": asset_url(version), "hash": sha}},
        "bin": "ledgebar.exe",
        "shortcuts": [["ledgebar.exe", "Ledgebar"]],
        "checkver": "github",
        "autoupdate": {
            "architecture": {"64bit": {"url": f"https://github.com/{REPO}/releases/download/v$version/ledgebar.exe"}}
        },
    }
    path = ROOT / "bucket" / "ledgebar.json"
    path.parent.mkdir(exist_ok=True)
    path.write_text(json.dumps(manifest, indent=4) + "\n", encoding="utf-8")
    print(f"wrote {path.relative_to(ROOT)}")


def winget(version: str, sha: str, released: str) -> None:
    d = ROOT / "packaging" / "winget" / "manifests" / "s" / "shuntacurosu" / "Ledgebar" / version
    d.mkdir(parents=True, exist_ok=True)
    header = f"# Created by scripts/package-manifests.py\n"
    files = {
        f"{WINGET_ID}.yaml": f"""{header}# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.{MANIFEST_VERSION}.schema.json

PackageIdentifier: {WINGET_ID}
PackageVersion: {version}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: {MANIFEST_VERSION}
""",
        f"{WINGET_ID}.installer.yaml": f"""{header}# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{MANIFEST_VERSION}.schema.json

PackageIdentifier: {WINGET_ID}
PackageVersion: {version}
InstallerType: portable
Commands:
- ledgebar
ReleaseDate: {released}
Installers:
- Architecture: x64
  InstallerUrl: {asset_url(version)}
  InstallerSha256: {sha.upper()}
ManifestType: installer
ManifestVersion: {MANIFEST_VERSION}
""",
        f"{WINGET_ID}.locale.en-US.yaml": f"""{header}# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{MANIFEST_VERSION}.schema.json

PackageIdentifier: {WINGET_ID}
PackageVersion: {version}
PackageLocale: en-US
Publisher: shuntacurosu
PublisherUrl: https://github.com/shuntacurosu
PublisherSupportUrl: https://github.com/{REPO}/issues
PackageName: Ledgebar
PackageUrl: https://github.com/{REPO}
License: MIT
LicenseUrl: https://github.com/{REPO}/blob/main/LICENSE
ShortDescription: {DESCRIPTION}
Description: |-
  Ledgebar shows the output of xbar-compatible plugins as text on the Windows taskbar.
  Plugins can be shell, Python, PowerShell, Node.js, Ruby or batch scripts.
  It is an independent project and is not affiliated with xbar.
Moniker: ledgebar
Tags:
- bitbar
- menubar
- system-tray
- taskbar
- xbar
ReleaseNotesUrl: https://github.com/{REPO}/releases/tag/v{version}
ManifestType: defaultLocale
ManifestVersion: {MANIFEST_VERSION}
""",
    }
    for name, body in files.items():
        (d / name).write_text(body, encoding="utf-8")
    print(f"wrote {d.relative_to(ROOT)}/ ({len(files)} files)")


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    version = sys.argv[1].removeprefix("v")
    url = asset_url(version)
    print(f"hashing {url}")
    sha = sha256_of(url)
    print(f"sha256 {sha}")
    scoop(version, sha)
    winget(version, sha, release_date(version))


if __name__ == "__main__":
    main()
