---
name: release
description: Ledgebar の新しいバージョンを出す手順（ビルド、GitHub Release、ハッシュ確認、winget マニフェストの更新）。「リリースして」「vX.Y.Z を出して」で使う。
---

# Ledgebar のリリース

公開操作（push、Release 作成、winget-pkgs への PR）は、その都度ユーザーに確認してから行う。

1. `Cargo.toml` の `[package]` の `version` を上げる。**正規表現で置換しない**（`0.1.1` のつもりの
   パターンが windows クレートの `"0.101"` に一致して書き換わったことがある）。`git diff Cargo.toml` が 1 行だけか確かめる。
   `cargo test` が通ることを確認する。
2. 起動中の Ledgebar を止め（ロックで上書きできないため）、`cargo build --release`。続けてインストーラーを作る:
   `& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" /DAppVersion=X.Y.Z installer\ledgebar.iss`
   exe とインストーラーの両方の `VersionInfo.ProductVersion` が X.Y.Z か確かめる。
   インストールとアンインストールを試すなら `/VERYSILENT /SUPPRESSMSGBOXES`。PowerShell の `Start-Process -Wait` は
   インストーラーが最後に起動した Ledgebar の終了まで待って固まるので、`$p.WaitForExit()` を使う。
   試験で作られた `%APPDATA%\Ledgebar` は消して元に戻す。
3. 変更をコミットして push する。
4. Release を作る。**prerelease にしない**（README の `releases/latest` が 404 になる）。
   ```powershell
   gh release create vX.Y.Z target/installer/ledgebar-setup.exe target/release/ledgebar.exe --repo shuntacurosu/ledgebar --target main `
     --title "Ledgebar vX.Y.Z" --notes-file <notes.md> --latest
   ```
   ノートには変更点、既知の未対応、本家へのクレジット、SHA-256 を書く。
5. `releases/latest/download/` から 2 つともダウンロードし直し、SHA-256 がローカルのものと一致するか確かめる。
6. `python scripts/package-manifests.py X.Y.Z` で `packaging/winget/...` を生成し、`winget validate --manifest <dir>` を通してから、コミットして push する。
7. winget: `packaging/winget/manifests/...` を microsoft/winget-pkgs の同じパスに置いて PR を出す
   （ユーザー確認のうえで）。初回の審査が通るまでは README に winget を書かない。
