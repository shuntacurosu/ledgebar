---
paths:
  - ".github/**"
  - "installer/**"
  - "scripts/package-manifests.py"
  - "packaging/**"
  - "Cargo.toml"
---

# CI・インストーラー・配布の失敗録

将来 lint・テスト・CI のチェックに落とす候補。新しく踏んだらここに足す。

| 起きたこと | 原因 | いまの対策 |
|---|---|---|
| CI の版数照合で `0.1.2` ≠ `0.1.2` | Inno Setup の `ProductVersion` は末尾が空白やヌル文字で埋まっている。手元の表示では見えない | release.yml で `.Trim([char]0, ' ')` してから比べる |
| バージョン上げで windows クレートが `"0.1.2"` に化けてビルド失敗 | `0.1.1` の置換パターンの `.` が任意文字に一致し、`"0.101"` も書き換えた | 正規表現で置換しない。`git diff Cargo.toml` が 1 行か見る（release スキル） |
| サイレントインストールの試験が固まった | `Start-Process -Wait` は子孫プロセスの終了まで待つ。インストーラーが最後に起動した Ledgebar を待ち続けた | `$p.WaitForExit()` を使う |
| `scripts/__pycache__` が公開リポジトリに入った | Rust 化で `.gitignore` から `__pycache__/` を外した後、`py_compile` で検証した | `__pycache__/` は消さない。`git add -A` の前に `git status --short` を見る |
| `.github/workflows/` の push が拒否される | GitHub のトークンに `workflow` 権限が無いと、ワークフローのファイルは push できない | トークンに `workflow` を足す（`gh auth refresh -s workflow`、ブラウザでの承認が要る） |
| prerelease で出したら README の DL リンクが 404 | `releases/latest` は prerelease を含まない | prerelease にしない |
| `winget uninstall` が管理者の PowerShell で失敗 | ユーザー単位のパッケージは管理者特権からはアンインストールできない（winget の仕様） | 普通の PowerShell で実行する |
| インストーラーの実行で SmartScreen の「PC が保護されました」 | 未署名。評判がファイルのハッシュ単位でしか貯まらず、リリースごとにゼロに戻る | 当面は「詳細情報 → 実行」。根本策はコード署名（SignPath Foundation に申請予定） |
| portable 形式の winget では、アンインストール後にショートカットと Run キーが残る | winget は自分が置いた物しか消さない | Inno Setup のインストーラーにし、アンインストーラーで消す |
