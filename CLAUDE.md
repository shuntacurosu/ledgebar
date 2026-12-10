# Ledgebar

xbar 互換プラグインの出力を、Windows 10/11 のタスクバー上に文字で表示する Rust 製アプリ。
Windows のトレイアイコンは文字を出せないので、タスクバーを owner にした最前面の layered ウィンドウを
通知領域の左に重ねて描く。Explorer には何も注入しない。

公開リポジトリ: https://github.com/shuntacurosu/ledgebar （README は英語。世界の Windows ユーザー向け）

## コマンド

```powershell
cargo build --release          # target\release\ledgebar.exe（約 400 KB）
cargo test                     # パーサー、更新間隔、自動起動のレジストリ
python scripts/check-repo.py   # 公開してはいけないファイル（キャッシュ、plugins/、他人のプラグイン）が追跡されていないか
$env:LEDGEBAR_PLUGINS = "$PWD\plugins"; .\target\release\ledgebar.exe   # 開発用の個人フォルダ plugins\（コミットされない）を使う
python scripts/record-demo.py  # docs/demo.gif を撮り直す（Ledgebar 起動中、約 15 秒マウスを動かす）
python scripts/bump-version.py <version>         # バージョンを上げる唯一の手段（Cargo.toml だけが版数の置き場所）
python scripts/package-manifests.py              # リリース後に winget のマニフェストを生成（版数と AppId は自動で読む）
python -m unittest discover -s scripts -p "test_*.py"   # スクリプトのテスト（CI でも実行）
uv run --with pillow scripts/make-icon.py        # assets/ledgebar.ico と docs/icon.png を描き直す
pwsh scripts/build-installer.ps1                 # target\installer\ledgebar-setup.exe（版数は Cargo.toml から）
pwsh scripts/test-installer.ps1                  # インストールとアンインストールを往復して検査（CI でも実行）
```

CI（`.github/workflows/ci.yml`）は `RUSTFLAGS=-D warnings` で警告をエラーにする。手元でも同じ条件で通してから push する。
配布物は `v*` タグを push すると `.github/workflows/release.yml` がビルドし、ドラフトの Release を作る（手元のビルドは配らない）。

起動中の exe はロックされていて `cargo build --release` が失敗するので、先に止める（メニュー → Quit Ledgebar）。
二重起動は Mutex `Local\ledgebar` で防いでいる。

## 構成

- `src/main.rs`  ウィンドウ、メッセージループ、位置合わせ、メニューの切り替えループ
- `src/render.rs`  Direct2D / DirectWrite で layered ウィンドウに描く
- `src/menu.rs`  Win32 ポップアップメニューと、メニュー中の切り替えフック
- `src/plugin.rs`  プラグインの検出と実行（1 プラグイン 1 スレッド）
- `src/parse.rs`  xbar 出力のパーサー
- `src/autostart.rs`  HKCU の Run キーによるログイン時起動
- `examples/plugins/`  同梱サンプル。build.rs が自動で exe に埋め込み、初回起動で書き出す
- `plugins/`  開発用の個人プラグインフォルダ。丸ごと `.gitignore` 済み（本家のプラグインを置いてよい）
- `src/shortcut.rs`  スタートメニューのショートカット（Quit 後に Windows キーの検索で戻れるように）
- `build.rs`  アイコンとバージョン情報（製品名、バージョン、著作権）を exe に埋め込む。バージョンは Cargo.toml から取る
- `installer/ledgebar.iss`  Inno Setup のインストーラー（ユーザー単位、管理者不要）。アンインストールで
  exe・ショートカット・Run キー・`HKCU\Software\Ledgebar` を消し、プラグインは残す。AppId は絶対に変えない
- `packaging/winget/`  microsoft/winget-pkgs へ出すマニフェスト（InstallerType: inno）。**インストールは winget 前提**
  （Scoop はやらない）。portable にしないのは、winget uninstall がアプリの作った物を消せないため

## 守ること

- **本家 xbar への敬意。** 名前に「xbar」を入れない、後継を名乗らない、README のクレジット節
  (Standing on the shoulders of xbar) を削らない。Mac の人には xbar を勧める姿勢を保つ。
- **xbar-plugins のプラグインは同梱しない。** リポジトリ全体のライセンスがなく、権利は各作者にある。
  開発用の `plugins/` は丸ごと `.gitignore` 済み。同梱するのは `examples/plugins/` の自作サンプルだけ。
- **デモや画像に個人情報を出さない。** claude-today のメニューにはプロジェクト名が出るので開かない。
  デスクトップやトレイアイコンも映さない（`scripts/record-demo.py` が対策済み。手で撮らない）。
- **GUI の確認でユーザーのマウスを動かす前に一言断る。** 動かさずに済む確認
  （`WindowFromPoint` での当たり判定、ffmpeg でのキャプチャ）を先にやる。
- README の主張は実装と一致させる（互換表の Supported / Not yet を正直に）。
- コミットの作者は shuntacurosu の noreply アドレス（`git config` 済み）。本物のメールを入れない。

## 失敗の記録

失敗や罠を踏んだら、直すだけで終わらせず、原因と対策を書き残す（のちに lint・テスト・CI へ落とす候補にする）。
- 配布・CI・インストーラー → `.claude/rules/ci-release.md`（失敗録の表）
- Win32 の UI → `.claude/rules/win32-ui.md`、windows クレート → `.claude/rules/windows-crate.md`、プラグイン実行 → `.claude/rules/plugins.md`
- 機械化済みのもの: 警告をエラーにする CI（match の腕の取り違えを止める）、release.yml のタグと版数の照合

## 判断の経緯

- Python + tkinter の試作から Rust に移した。理由: 単体 exe（364 KB）、PyInstaller はウイルス対策ソフトに
  誤検知されやすい、Tk の `<Leave>` が layered ウィンドウで誤発火する、カラー絵文字が出せない。
- タスクバーへ埋め込む（TrafficMonitor 方式）のではなく、owner 付きの別ウィンドウにした。
  Explorer の内部構造に依存しないので Windows の更新で壊れにくい。
