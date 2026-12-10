---
paths:
  - "src/**"
  - "scripts/record-demo.py"
---

# GUI の確かめ方

- 先にマウスを動かさない確認をする。当たり判定は `WindowFromPoint`（クラス名 `LedgebarWindow`）、
  見た目は ffmpeg の `gdigrab` で撮る。PowerShell の `CopyFromScreen` には Win11 のメニューが写らない。
- メニューの有無は `EnumWindows` でクラス名 `#32768` の可視ウィンドウを探す。
- マウスやキーボードを動かす確認は、そのあとに短く。終わったらカーソルを元の位置に戻し、起動した Ledgebar は止める。
