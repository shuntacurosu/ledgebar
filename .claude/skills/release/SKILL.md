---
name: release
description: Ledgebar の新しいバージョンを出す手順（バージョン更新、タグで CI ビルド、ドラフト Release の公開、ハッシュ確認、winget マニフェストの更新）。「リリースして」「vX.Y.Z を出して」で使う。
---

# Ledgebar のリリース

配布物は手元ではなく GitHub Actions（`.github/workflows/release.yml`）で作る。
公開操作（push、タグ、Release の公開、winget-pkgs への PR）は、その都度ユーザーに確認してから行う。

1. `python scripts/bump-version.py X.Y.Z` でバージョンを上げる（Cargo.toml と Cargo.lock）。手で書き換えない。
   バージョンの置き場所は Cargo.toml だけで、exe・インストーラー・winget マニフェストはそこから読む。
2. CLAUDE.md の「コマンド」をローカルで通す（CI と同じ）。
2.5 コミットして push し、タグを push する: `git tag vX.Y.Z; git push origin vX.Y.Z`
   タグと `Cargo.toml` のバージョンが違うと、ワークフローが止まる。
3. `gh run watch` でワークフローを見届ける。ドラフトの Release に `ledgebar-setup.exe`、`ledgebar.exe`、`SHA256SUMS.txt` が付く。
4. ノートを書いて `python scripts/publish-release.py --notes <notes.md>`。公開・照合・winget マニフェストの生成と検証まで行う。
5. `packaging/` をコミットして push する。
6. winget: `packaging/winget/manifests/...` を microsoft/winget-pkgs の同じパスに置いて PR を出す（ユーザーのアカウントで）。
   - ローカル試験は `winget settings --enable LocalManifestFiles`（管理者）→ `winget install --manifest <dir>`。
   - **ユーザー単位のパッケージは、管理者の PowerShell からは `winget uninstall` できない**（winget の仕様）。普通の PowerShell で消す。
   - 初回の審査が通るまでは README に winget を書かない。
