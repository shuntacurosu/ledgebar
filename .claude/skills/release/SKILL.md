---
name: release
description: Ledgebar の新しいバージョンを出す手順（バージョン更新、タグで CI ビルド、ドラフト Release の公開、ハッシュ確認、winget マニフェストの更新）。「リリースして」「vX.Y.Z を出して」で使う。
---

# Ledgebar のリリース

配布物は手元ではなく GitHub Actions（`.github/workflows/release.yml`）で作る。
公開操作（push、タグ、Release の公開、winget-pkgs への PR）は、その都度ユーザーに確認してから行う。

1. `python scripts/bump-version.py X.Y.Z` でバージョンを上げる（Cargo.toml と Cargo.lock）。手で書き換えない。
   バージョンの置き場所は Cargo.toml だけで、exe・インストーラー・winget マニフェストはそこから読む。
2. CI と同じ条件で確かめる: `$env:RUSTFLAGS='-D warnings'; cargo test --locked; cargo build --release --locked`
3. インストーラーを手元で試すなら（起動中の Ledgebar は止まる）: `cargo build --release; pwsh scripts/build-installer.ps1; pwsh scripts/test-installer.ps1`
   CI も同じ 2 つのスクリプトで、毎回インストールとアンインストールを往復している。
4. コミットして push し、タグを push する: `git tag vX.Y.Z; git push origin vX.Y.Z`
   タグと `Cargo.toml` のバージョンが違うと、ワークフローが止まる。
5. `gh run watch` でワークフローを見届ける。ドラフトの Release に `ledgebar-setup.exe`、`ledgebar.exe`、`SHA256SUMS.txt` が付く。
6. ノートを書いて `python scripts/publish-release.py --notes <notes.md>` を実行する。スクリプトがやること:
   ノートに Code signing policy へのリンクと xbar へのクレジットがあるか確認 → ドラフトに 3 ファイルがあるか確認 →
   latest として公開（prerelease にはしない）→ releases/latest になったか確認 → ダウンロードし直して SHA256SUMS.txt と照合 →
   winget マニフェストを生成して `winget validate`。
7. `packaging/` をコミットして push する。
8. winget: `packaging/winget/manifests/...` を microsoft/winget-pkgs の同じパスに置いて PR を出す（ユーザーのアカウントで）。
   - ローカル試験は `winget settings --enable LocalManifestFiles`（管理者）→ `winget install --manifest <dir>`。
   - **ユーザー単位のパッケージは、管理者の PowerShell からは `winget uninstall` できない**（winget の仕様）。普通の PowerShell で消す。
   - 初回の審査が通るまでは README に winget を書かない。
