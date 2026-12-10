---
paths:
  - "src/**/*.rs"
  - "Cargo.toml"
---

# windows クレート (0.101) の罠

- **match の腕に、スコープに無い定数名を書くと「何にでも一致する変数束縛」になる。**
  `WM_MOUSELEAVE` は `Win32_UI_Controls` 側にあり、未 import のまま書いたら以降の腕が全部死んだ。
  `unreachable pattern` / `unused variable: WM_...` の警告は必ず潰す。`WM_MOUSELEAVE` は main.rs で自前定義している。
- `CreateMutexW` は `Win32_Security` 機能が要る。
- `DrawTextLayout` の原点は `windows_numerics::Vector2`（`windows` からは再エクスポートされない。
  `windows-numerics` を直接依存に入れている）。
- 機能を足すときは、関数の場所を `~/.cargo/registry/src/*/windows-0.101.0/src/Windows/Win32/` で grep する。
  「configured out」のエラーは、どの機能でゲートされているかを教えてくれる。
- 新しい Win32 の定数が欲しいだけなら、機能を丸ごと足すより、その 1 つを自前で定義する。
