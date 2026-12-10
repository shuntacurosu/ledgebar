---
paths:
  - "README.md"
  - "docs/**"
  - "scripts/**"
  - "bucket/**"
  - "packaging/**"
---

# 公開物（README・デモ・配布マニフェスト）

- README はスター獲得のための玄関。冒頭はデモ GIF、3 行で価値、本家へのクレジット、Quick start の順を崩さない。
- 主張は検証してから書く。互換表の Supported / Not yet は実装と一致させる。数字（exe サイズ、プラグインの互換率）も実測値。
- `docs/demo.gif` は `scripts/record-demo.py` でだけ作る。手で撮ると、デスクトップ・トレイアイコン・
  claude-today のメニュー（プロジェクト名）が映り込む。
- `bucket/ledgebar.json` と `packaging/winget/` は `scripts/package-manifests.py <version>` で生成し、手で編集しない。
  ハッシュはリリース済みの exe から取る（ローカルの再ビルドはバイト一致しない）。
- winget は審査を通るまで README に書かない（`winget install` が失敗する案内を出さない）。
- リリースは prerelease にしない。README の `releases/latest` が 404 になる。
