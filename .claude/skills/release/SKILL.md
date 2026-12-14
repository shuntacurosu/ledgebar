---
name: release
description: Ledgebar の新しいバージョンを出す手順（版数更新、タグで CI ビルド、ドラフトの公開、winget マニフェスト）。「リリースして」「vX.Y.Z を出して」で使う。
---

# Ledgebar のリリース

配布物は手元ではなく GitHub Actions が作る。CI（ci.yml）がコミットごとにテスト・ビルド・インストーラーの往復・版数の照合をして
成果物 `ledgebar-<sha>` を残し、release.yml はタグのコミットのそれをドラフトに載せるだけ（何もビルドしない）。ここまでは Claude が進めてよい
（CLAUDE.md「自律の範囲」）。winget-pkgs への PR はメンテナー本人のアカウントで出すので、準備して報告する。

1. `python scripts/bump-version.py X.Y.Z`。版数の置き場所は Cargo.toml だけ。
2. コミットして push し、続けて `git tag vX.Y.Z; git push origin vX.Y.Z`（commit 前の検査は pre-commit フックが、
   インストーラーの往復は CI がやるので、手元で繰り返さない）。タグと Cargo.toml の版数が違うと release.yml が止まる。
3. Release の run を `gh run watch` で見届ける。CI の終わりを待ってから数秒で終わる。ドラフトの Release に `publish-release.py` の `ASSETS`（exe 2 つ、`SHA256SUMS.txt`、`THIRD-PARTY-NOTICES.md`）が付く。
   - 「Create draft release」が GitHub 側の HTTP 500 で落ちたら（v0.2.0 で発生。手元の gh では作れた）:
     `gh release create vX.Y.Z --draft --verify-tag --title "Ledgebar vX.Y.Z" --notes x` →
     `gh run download <CI run> -n ledgebar-<sha> -D <dir>` → `SHA256SUMS.txt` と照合 → `gh release upload vX.Y.Z <dir>/*`。CI が作ったものだけを上げる。
4. ノートを書いて `python scripts/publish-release.py --notes <notes.md>`。公開・照合・winget マニフェストの生成と検証まで行う。
5. `packaging/` をコミットして push する。
6. winget-pkgs への PR の材料（`packaging/winget/manifests/...` の 3 ファイルと PR 本文）をメンテナーに渡す。
   - ローカル試験は `winget settings --enable LocalManifestFiles`（管理者）→ `winget install --manifest <dir>`。
   - ユーザー単位のパッケージは、管理者の PowerShell からは `winget uninstall` できない（winget の仕様）。
   - 初回の審査が通るまでは README に winget を書かない。
   - `Validation-Executable-Error` が付いたら: 検証は入った exe を引数なしで実行し、常駐する Ledgebar は強制終了で -1 になる。
     PR のコメントで、`ledgebar.exe --version` は 0 で終わるので `@wingetbot installationmetadata exe add ledgebar.exe --version` を
     お願いしたいと書く（モデレーターが実行する。他のパッケージもこれで通っている）。v0.2.12 から C ランタイムを exe に含めているので、VC++ 再頒布パッケージは要らないと書き添えてよい。
     このラベルは自動の再検証では消えない（マニフェストを直して push しても、モデレーターの操作まで付いたまま）。コメントはメンテナー本人が書く。
