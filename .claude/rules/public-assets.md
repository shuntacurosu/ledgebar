---
paths:
  - "README.md"
  - "docs/**"
  - "packaging/**"
---

# 公開物（README・配布マニフェスト）

- **本家 xbar への敬意。** 名前に「xbar」を入れない、後継を名乗らない、クレジット節
  (Standing on the shoulders of xbar) を削らない、Mac の人には xbar を勧める（FAQ と クレジット節）。
- **README はユーザーに使ってもらうための玄関（メンテナーの方針、2026-12-12）。** 冒頭は一行の価値 → デモ GIF →
  ダウンロード、続いて「何を表示できるか」の具体例、Get started（3 手順）、プラグインの足し方、自作、ユーザー目線の FAQ
  （安全か、重くないか、アンインストール）。互換表・仕組み・ビルド方法は「For plugin authors」の折りたたみに入れ、
  クレジット節はその後に置く。読み手が最初に知りたいのは「何ができて、どう始めるか」。
- 主張は確かめてから書く。互換表、数字（exe サイズ、CPU とメモリ、プラグインの互換率）、他のツールについての記述。
  CPU とメモリは verify-ledgebar の fixture を 120 秒動かして測った値（2026-12-12: 0.4% / 60 MB）。
- `packaging/winget/` は `scripts/publish-release.py` が生成する。手で編集しない。
- winget は審査を通るまで README に書かない（`winget install` が失敗する案内を出さない）。
