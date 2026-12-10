---
paths:
  - "src/plugin.rs"
  - "src/parse.rs"
  - "plugins/**"
---

# プラグイン実行の罠

- PATH 上の `bash.exe` は WSL の `System32\bash.exe` のことがある。`git.exe` から親を辿って
  Git for Windows の `bin\bash.exe`（隣に `usr\bin` がある所）を使う。`git.exe` は `Git\cmd` と
  `Git\mingw64\bin` のどちらで見つかることもある。
- PowerShell の出力はリダイレクト時に OEM コードページ（日本語環境なら cp932）になる。
  `[Console]::OutputEncoding=[Text.Encoding]::UTF8` を先に実行してから本体を呼ぶ。
  pwsh が無ければ Windows 標準の `powershell.exe` で動かす。
- Python には `PYTHONIOENCODING=utf-8` と `PYTHONUTF8=1` を渡す（cp932 で絵文字を print すると落ちる）。
- 子プロセスは `CREATE_NO_WINDOW`。付けないと更新のたびにコンソールが一瞬出る。
- 実行中の親を落とすと、bash の子が `bash.exe.stackdump` を残すことがある（害はない。`.gitignore` 済み）。
- 1 秒未満の更新間隔は 1 秒に切り上げる（子プロセスの起動が追いつかない）。
- 書式の仕様は xbar-plugins の CONTRIBUTING.md。`---` 前の複数行はヘッダとして 5 秒ごとに巡回。
  `--` の数で入れ子。親が無い深い行は入れられる一番深い所へ。
- `color=` はタスクバーの文字にだけ効く。ネイティブメニューの項目には色を付けられない（README の互換表にも明記）。
- 本家の `ethusd.1m.sh` は、価格が小数点なしで返ると末尾 1 文字を削る（本家の正規表現のクセ。アプリの不具合ではない）。
- 同梱サンプルを変えたら `src/main.rs` の `EXAMPLES`（`include_str!`）にも反映される。ファイル名を変えるなら両方直す。
