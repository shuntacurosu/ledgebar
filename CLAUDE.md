# Ledgebar

xbar 互換プラグインの出力を、Windows 10/11 のタスクバー上に文字で表示する Rust 製アプリ。
Windows のトレイアイコンは文字を出せないので、タスクバーを owner にした最前面の layered ウィンドウを
通知領域の左に重ねて描く。Explorer には何も注入しない。

公開リポジトリ: https://github.com/shuntacurosu/ledgebar （README は英語。世界の Windows ユーザー向け）

## コマンド

ローカルと CI は同じコマンドで、警告はエラーになる（`.cargo/config.toml`）。

```powershell
cargo test --locked; cargo build --release --locked
python scripts/check-repo.py                              # 公開してはいけないファイルが追跡されていないか
python -m unittest discover -s scripts -p "test_*.py"     # スクリプトのテスト
pwsh scripts/build-installer.ps1; pwsh scripts/test-installer.ps1   # インストーラーを作り、往復して検査
$env:LEDGEBAR_PLUGINS = "$PWD\plugins"; .\target\release\ledgebar.exe   # 開発用の個人フォルダ plugins\ で起動
python scripts/bump-version.py <version>                  # 版数を上げる唯一の手段
python scripts/publish-release.py --notes <notes.md>      # タグで CI が作ったドラフトを公開する唯一の手段
python scripts/record-demo.py                             # docs/demo.gif を撮り直す（約 15 秒マウスを動かす）
uv run --with pillow scripts/make-icon.py                 # assets/ledgebar.ico と docs/icon.png を描き直す
```

起動中の exe はロックされていて `cargo build --release` が失敗する。先に止める（メニュー → Quit Ledgebar）。
リリースの手順は `.claude/skills/release/SKILL.md`。

## 構成

- `src/main.rs` ウィンドウ、メッセージループ、メニューの切り替えループ。`src/layout.rs` 項目の並び（StickyWidths）
- `src/render.rs` Direct2D / DirectWrite で layered ウィンドウに描く。`src/menu.rs` Win32 メニューと切り替えフック、HitMap
- `src/plugin.rs` プラグインの検出と実行。`src/parse.rs` xbar 出力のパーサー
- `src/autostart.rs` Start at Login（HKCU の Run キー）。`src/shortcut.rs` スタートメニューのショートカット
- `build.rs` アイコン・版情報と、`examples/plugins/` のサンプルを exe に埋め込む
- `installer/ledgebar.iss` Inno Setup。AppId の置き場所はここだけ
- `packaging/winget/` winget-pkgs へ出すマニフェスト（`publish-release.py` が生成）。インストールは winget 前提
- `plugins/` 開発用の個人フォルダ（コミットされない。xbar-plugins のプラグインを置いてよい）

## 規則と、それを強制しているもの

規則を足すときは、まず設計・型・lint・テストで強制できないか考える。文章だけの規則は、強制できない判断に限る。
同じ間違いが文章の規則をすり抜けて 2 回起きたら、その場でこの表の上の段（強制）に移す。

| 規則 | 強制しているもの |
|---|---|
| match の腕に未 import の定数を書かない（何にでも一致する変数になる） | `main.rs` の `#![deny(unreachable_patterns, non_snake_case)]` |
| 警告を残さない | `.cargo/config.toml`（ローカルと CI） |
| キャッシュ・クラッシュダンプ・`plugins/`・他人のプラグインをコミットしない | `scripts/check-repo.py`（CI） |
| 同梱サンプルの一覧を手で書かない | `build.rs` が `examples/plugins/` を自動で埋め込む |
| 版数を手で書き換えない（windows クレートの `0.101` を巻き込んだ） | `scripts/bump-version.py` とそのテスト、release.yml のタグと版数の照合 |
| AppId をコピーしない | `package-manifests.py` と `test-installer.ps1` が `ledgebar.iss` から読む |
| 数字が短くなっても項目をずらさない | `layout::StickyWidths` とそのテスト |
| prerelease で出さない、ノートに Code signing policy と xbar へのクレジットを入れる | `scripts/publish-release.py` とそのテスト |
| 配布物の版情報と、ダウンロードしたファイルのハッシュを確かめる | release.yml、`publish-release.py` |
| アンインストールで何も残さない、既定で自動起動を仕込まない | `scripts/test-installer.ps1`（CI） |
| デモ GIF に個人情報（デスクトップ、トレイ、claude-today のメニュー）を映さない | `scripts/record-demo.py` だけが GIF と `docs/demo.gif.sha256` を作り、`check-repo.py` が照合する（手で撮った GIF は CI で落ちる） |

強制できない判断（文章のみ）:

- **本家 xbar への敬意。** 名前に「xbar」を入れない、後継を名乗らない、README のクレジット節
  (Standing on the shoulders of xbar) を削らない、Mac の人には xbar を勧める。
- **README の主張は確かめてから書く。** 互換表の Supported / Not yet、数字、他のツールについての記述。
- **ユーザーのマウスやキーボードを動かす確認は、動かさない確認（`WindowFromPoint`、ffmpeg のキャプチャ）の後にする。**
- 失敗の記録の続きは `.claude/rules/`（強制できていないものだけ残す）。

## 自律の範囲

Claude が自分の判断で進めてよい: コード・テスト・文書の変更、main への push、CI の修正、
`bump-version.py` → タグ → `publish-release.py` によるリリース（CI が通っていること）。
人の判断が要る（まとめて報告して待つ）: メンテナー本人の名義で外に出るもの（winget-pkgs への PR、本家 issue への投稿、
SignPath への申請、CLA、SNS や記事）、リポジトリの設定（About、Topics、権限）、認証情報、名前や方針の変更。

## 判断の経緯

- Python + tkinter の試作から Rust に移した: 単体 exe、PyInstaller はウイルス対策ソフトに誤検知されやすい、
  Tk の `<Leave>` が layered ウィンドウで誤発火する、カラー絵文字が出せない。
- タスクバーへ埋め込む（TrafficMonitor 方式）のではなく、owner 付きの別ウィンドウにした:
  Explorer の内部構造に依存しないので、Windows の更新で壊れにくい。
- winget の portable ではなくインストーラーにした: portable だと winget uninstall がアプリの作った物を消せない。
