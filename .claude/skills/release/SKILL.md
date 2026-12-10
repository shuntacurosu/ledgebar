---
name: release
description: Ledgebar の新しいバージョンを出す手順（バージョン更新、タグで CI ビルド、ドラフト Release の公開、ハッシュ確認、winget マニフェストの更新）。「リリースして」「vX.Y.Z を出して」で使う。
---

# Ledgebar のリリース

配布物は手元ではなく GitHub Actions（`.github/workflows/release.yml`）で作る。
公開操作（push、タグ、Release の公開、winget-pkgs への PR）は、その都度ユーザーに確認してから行う。

1. `Cargo.toml` の `[package]` の `version` を上げる。**正規表現で置換しない**（`0.1.1` のつもりの
   パターンが windows クレートの `"0.101"` に一致して書き換わったことがある）。`git diff Cargo.toml` が
   1 行だけか確かめ、`cargo build` で `Cargo.lock` も更新する。
2. CI と同じ条件で確かめる: `$env:RUSTFLAGS='-D warnings'; cargo test --locked; cargo build --release --locked`
3. インストーラーを手元で試すなら（起動中の Ledgebar は止める）:
   `& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" /DAppVersion=X.Y.Z installer\ledgebar.iss`
   → `target\installer\ledgebar-setup.exe /VERYSILENT /SUPPRESSMSGBOXES` → `unins000.exe` で消す。
   - PowerShell の `Start-Process -Wait` は、インストーラーが最後に起動した Ledgebar の終了まで待って固まる。`$p.WaitForExit()` を使う。
   - 試験で作られた `%APPDATA%\Ledgebar` は消して元に戻す。
4. コミットして push し、タグを push する: `git tag vX.Y.Z; git push origin vX.Y.Z`
   タグと `Cargo.toml` のバージョンが違うと、ワークフローが止まる。
5. `gh run watch` でワークフローを見届ける。ドラフトの Release に `ledgebar-setup.exe`、`ledgebar.exe`、`SHA256SUMS.txt` が付く。
6. ドラフトのノートを書き換えて公開する。**prerelease にしない**（README の `releases/latest` が 404 になる）。
   ノートには変更点、既知の未対応、本家へのクレジット、`SHA256SUMS.txt` のハッシュ、
   README の「Code signing policy」節へのリンクを書く（SignPath の規約で、ダウンロードのページから参照させる必要がある）。
   ```powershell
   gh release edit vX.Y.Z --repo shuntacurosu/ledgebar --notes-file <notes.md> --draft=false --latest
   ```
7. `releases/latest/download/` から exe 2 つをダウンロードし直し、`SHA256SUMS.txt` と一致するか確かめる。
8. `python scripts/package-manifests.py X.Y.Z` で `packaging/winget/...` を生成し、`winget validate --manifest <dir>` を通してから、コミットして push する。
9. winget: `packaging/winget/manifests/...` を microsoft/winget-pkgs の同じパスに置いて PR を出す（ユーザーのアカウントで）。
   - ローカル試験は `winget settings --enable LocalManifestFiles`（管理者）→ `winget install --manifest <dir>`。
   - **ユーザー単位のパッケージは、管理者の PowerShell からは `winget uninstall` できない**（winget の仕様）。普通の PowerShell で消す。
   - 初回の審査が通るまでは README に winget を書かない。
