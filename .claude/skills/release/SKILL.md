---
name: release
description: Ledgebar の新しいバージョンを出す手順（ビルド、GitHub Release、ハッシュ確認、Scoop / winget マニフェストの更新）。「リリースして」「vX.Y.Z を出して」で使う。
---

# Ledgebar のリリース

公開操作（push、Release 作成、winget-pkgs への PR）は、その都度ユーザーに確認してから行う。

1. `Cargo.toml` の `version` を上げる。`cargo test` が通ることを確認する。
2. 起動中の Ledgebar を止め（ロックで上書きできないため）、`cargo build --release`。
3. 変更をコミットして push する。
4. Release を作る。**prerelease にしない**（README の `releases/latest` が 404 になる）。
   ```powershell
   gh release create vX.Y.Z target/release/ledgebar.exe --repo shuntacurosu/ledgebar --target main `
     --title "Ledgebar vX.Y.Z" --notes-file <notes.md> --latest
   ```
   ノートには変更点、既知の未対応、本家へのクレジット、SHA-256 を書く。
5. `releases/latest/download/ledgebar.exe` をダウンロードし直し、SHA-256 がローカルの exe と一致するか確かめる。
6. `python scripts/package-manifests.py X.Y.Z` で `bucket/ledgebar.json` と `packaging/winget/...` を更新し、コミットして push する。
   Scoop の利用者は `scoop update ledgebar` で受け取れる。
7. winget: `packaging/winget/manifests/...` を microsoft/winget-pkgs の同じパスに置いて PR を出す
   （ユーザー確認のうえで）。初回の審査が通るまでは README に winget を書かない。
