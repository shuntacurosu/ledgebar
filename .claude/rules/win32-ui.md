---
paths:
  - "src/main.rs"
  - "src/render.rs"
  - "src/menu.rs"
---

# Win32 UI の罠（実際に踏んだもの）

## 表示と当たり判定
- 完全に透明な画素（色キー透過・アルファ 0）はマウスも素通りしてタスクバーに届く。文字の上でしか
  反応しなくなる。背景はアルファ 1/255 で塗る（見た目は透明、全面でマウスを受ける）。
- 透明な背景に ClearType は使えない（色付きの縁が出る）。`D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE`。
- カラー絵文字は `D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`。
- 項目の幅は広がる方向にだけ追従させる（`Entry::min_w`）。毎回の文字幅に合わせると、数字や
  ヘッダの巡回のたびに左隣が全部ずれてちらつく。幅が変わったら同じ描画で位置も合わせる。
- タスクバーを owner（`GWLP_HWNDPARENT`）にすると z 順で常に上に来る。Explorer が再起動すると
  `Shell_TrayWnd` のハンドルが変わるので、毎回 `attach_to_taskbar` で比べて付け直す。
- 前面ウィンドウがモニター全体を覆っていたら隠す（全画面のゲームや動画の上に出さない）。

## メニュー
- `TrackPopupMenuEx` は閉じるまで戻らず、外側の 1 回目のクリックを「閉じる」に消費する。
  `WH_MSGFILTER`（`MSGF_MENU`）でマウスを覗き、別の項目に乗ったら `EndMenu` して切り替える。
- 表示前に `SetForegroundWindow`、後に `PostMessage(WM_NULL)`（しないと外をクリックしても閉じない）。
- 下端をタスクバー上辺に揃えるのは `TPM_BOTTOMALIGN`。見積もった高さで y をずらすと宙に浮く。
- ダークメニューは uxtheme の序数 135 / 136（非公開 API。失敗しても明るいメニューになるだけ）。
- メニュー表示中も wndproc にメッセージは届く。**`APP` の借用を握ったまま `track` を呼ばない。**

## 再入
- `UpdateLayeredWindow` や `ShowWindow` は wndproc を同期的に呼び返すことがある。
  `with_app` は `try_borrow_mut` で、借用中なら何もしない。`borrow_mut` に変えるとパニックする。

## 確認のしかた
- 当たり判定はマウスを動かさずに `WindowFromPoint` で調べられる。
- PowerShell の `CopyFromScreen` には Win11 のメニューが写らない。ffmpeg の `gdigrab` を使う。
