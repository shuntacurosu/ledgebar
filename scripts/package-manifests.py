"""Generate the winget manifests for a published release.

Usage:
    python scripts/package-manifests.py            # version from Cargo.toml
    python scripts/package-manifests.py 0.1.1

Downloads the installer (ledgebar-setup.exe) from the GitHub release v<version>, hashes it, and writes
    packaging/winget/manifests/s/shuntacurosu/Ledgebar/<ver>/   (copy to microsoft/winget-pkgs)
It removes the other versions: a winget-pkgs PR takes only the newest one.

The hash comes from the published asset, not from a local build. A local rebuild isn't byte-identical,
and winget rejects a hash that doesn't match the download.
"""

import hashlib
import re
import shutil
import subprocess
import tomllib
import sys
import urllib.request
from datetime import date
from pathlib import Path

REPO = "shuntacurosu/ledgebar"
ROOT = Path(__file__).resolve().parent.parent
DESCRIPTION = "Put any script's output on your Windows taskbar. Runs xbar plugins on Windows 11."
WINGET_ID = "shuntacurosu.Ledgebar"
MANIFEST_VERSION = "1.28.0"
WINDOWS_11 = "10.0.22000.0"
USAGE = "usage: python scripts/package-manifests.py [X.Y.Z]   (default: version from Cargo.toml)"


def product_code() -> str:
    """Inno Setup の ProductCode ({AppId}_is1)"""
    iss = (ROOT / "installer" / "ledgebar.iss").read_text(encoding="utf-8")
    m = re.search(r"^AppId=\{\{([0-9A-Fa-f-]{36})\}", iss, re.M)
    if not m:
        raise SystemExit("AppId={{GUID} not found in installer/ledgebar.iss")
    return "{" + m.group(1).upper() + "}_is1"


def cargo_version() -> str:
    return tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]


def installer_url(version: str) -> str:
    return f"https://github.com/{REPO}/releases/download/v{version}/ledgebar-setup.exe"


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


def winget(version: str, sha: str, released: str) -> None:
    d = ROOT / "packaging" / "winget" / "manifests" / "s" / "shuntacurosu" / "Ledgebar" / version
    shutil.rmtree(d.parent, ignore_errors=True)
    d.mkdir(parents=True)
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
InstallerLocale: en-US
InstallerType: inno
Scope: user
MinimumOSVersion: {WINDOWS_11}
UpgradeBehavior: install
ProductCode: '{product_code()}'
ReleaseDate: {released}
Installers:
- Architecture: x64
  InstallerUrl: {installer_url(version)}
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
    if len(sys.argv) > 2:
        sys.exit(USAGE)
    version = sys.argv[1].removeprefix("v") if len(sys.argv) == 2 else cargo_version()
    url = installer_url(version)
    print(f"hashing {url}")
    sha = sha256_of(url)
    print(f"sha256 {sha}")
    winget(version, sha, release_date(version))


if __name__ == "__main__":
    main()
