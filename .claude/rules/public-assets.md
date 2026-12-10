---
paths:
  - "README.md"
  - "docs/**"
  - "packaging/**"
---

# 公開物（README・配布マニフェスト）

- **本家 xbar への敬意。** 名前に「xbar」を入れない、後継を名乗らない、クレジット節
  (Standing on the shoulders of xbar) を削らない、Mac の人には xbar を勧める。
- README はスター獲得のための玄関。冒頭はデモ GIF、3 行で価値、本家へのクレジット、Quick start の順を崩さない。
- 主張は確かめてから書く。互換表の Supported / Not yet、数字（exe サイズ、プラグインの互換率）、他のツールについての記述。
- `packaging/winget/` は `scripts/publish-release.py` が生成する。手で編集しない。
- winget は審査を通るまで README に書かない（`winget install` が失敗する案内を出さない）。
