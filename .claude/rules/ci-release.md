---
paths:
  - ".github/**"
  - "installer/**"
  - "scripts/**"
  - "packaging/**"
  - "Cargo.toml"
---

# CI・インストーラー・配布: まだ強制できていない罠

強制できたものは CLAUDE.md の「規則と、それを強制しているもの」の表にある。ここに残すのは、
コードやテストで防げないものだけ。新しく踏んだら足し、強制できたら表へ移してここから消す。

| 罠 | 原因 | 対処 |
|---|---|---|
| `.github/workflows/` の push が拒否される | GitHub のトークンに `workflow` 権限が無い | `gh auth refresh -s workflow`（ブラウザでの承認が要るので人に頼む） |
| `winget uninstall` が管理者の PowerShell で失敗する | ユーザー単位のパッケージは管理者特権からは消せない（winget の仕様） | 普通の PowerShell で実行する |
| インストーラーで SmartScreen の「PC が保護されました」 | 未署名。評判がリリースごとにゼロに戻る | 当面は「詳細情報 → 実行」。根本策はコード署名（`code-signing.md`） |
| Git Bash から起動した pwsh で `cargo` が見つからない | `~/.cargo/bin` が Git Bash の PATH に無い | PATH を読み直した PowerShell から実行する |
| CI のランナーで `Set-ItemProperty` が Run キーを見つけられない | GitHub の Windows ランナーには `HKCU\...\CurrentVersion\Run` キーがそもそも無い（アプリの `RegSetKeyValueW` はキーごと作るので影響なし） | テストで値を書く前に `New-Item -Force` でキーを作る |
| Python で書き換えたファイルを Write ツールで上書きできない | ツールが「読み込み後に変更された」と判定する（前回の Read 以降に別の手段で変えたため） | Write の前に Read し直す。番号付きの手順などは Python で部分置換せず、読み直して書き直す |
