---
paths:
  - "src/**"
---

# GUI を変えたら

`src/` を変えたら、`.claude/skills/verify-ledgebar/` の手順で実物を操作して確かめる（`cargo test` は GUI を通らない）。
機能を足したり挙動を変えたりしたら、同じ変更で `features/` の地図も直す。
