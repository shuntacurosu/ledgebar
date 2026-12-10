---
name: release
description: Ledgebar の新しいバージョンを出す手順（版数更新、タグで CI ビルド、ドラフトの公開、winget マニフェスト）。「リリースして」「vX.Y.Z を出して」で使う。
---

# Ledgebar のリリース

配布物は手元ではなく GitHub Actions（`.github/workflows/release.yml`）が作る。ここまでは Claude が進めてよい
（CLAUDE.md「自律の範囲」）。winget-pkgs への PR はメンテナー本人のアカウントで出すので、準備して報告する。

1. `python scripts/bump-version.py X.Y.Z`。版数の置き場所は Cargo.toml だけ。
2. CLAUDE.md の「コマンド」をローカルで通す（CI と同じ）。
3. コミットして push し、`git tag vX.Y.Z; git push origin vX.Y.Z`。タグと Cargo.toml の版数が違うとワークフローが止まる。
4. `gh run watch` で見届ける。ドラフトの Release に `publish-release.py` の `ASSETS`（exe 2 つ、`SHA256SUMS.txt`、`THIRD-PARTY-NOTICES.md`）が付く。
   - 「Create draft release」が GitHub 側の HTTP 500 で落ちたら（v0.2.0 で発生。手元の gh では作れた）:
     `gh release create vX.Y.Z --draft --verify-tag --title "Ledgebar vX.Y.Z" --notes x` →
     `gh run download <run> -n ledgebar-X.Y.Z -D <dir>` → `SHA256SUMS.txt` と照合 → `gh release upload vX.Y.Z <dir>/*`。CI が作ったものだけを上げる。
5. ノートを書いて `python scripts/publish-release.py --notes <notes.md>`。公開・照合・winget マニフェストの生成と検証まで行う。
6. `packaging/` をコミットして push する。
7. winget-pkgs への PR の材料（`packaging/winget/manifests/...` の 3 ファイルと PR 本文）をメンテナーに渡す。
   - ローカル試験は `winget settings --enable LocalManifestFiles`（管理者）→ `winget install --manifest <dir>`。
   - ユーザー単位のパッケージは、管理者の PowerShell からは `winget uninstall` できない（winget の仕様）。
   - 初回の審査が通るまでは README に winget を書かない。
