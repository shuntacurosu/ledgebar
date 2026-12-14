---
paths:
  - "README.md"
  - "installer/**"
  - ".github/**"
  - "src/autostart.rs"
  - "src/shortcut.rs"
  - "src/net.rs"
  - "src/catalog.rs"
  - "src/browser.rs"
---

# コード署名（SignPath Foundation に申請予定）

未署名だと SmartScreen が「PC が保護されました」を出し、評判がファイルのハッシュ単位でしか貯まらない
（リリースごとにゼロに戻る）。署名すれば評判が証明書単位で貯まる。Azure Artifact Signing は、
個人の受付が止まっている（米国・カナダの組織のみ）という報告があるので使えない見込み。

## SignPath Foundation の規約（signpath.org/terms、2026-12 時点。規約自体が Draft 扱い）

- 満たしている: OSI ライセンス（MIT）、独自コードなし、公開済み、保守中、CI でソースから検証可能なビルド、
  製品名・バージョン属性の統一、アンインストール手段。
- **評判**: 「誰も知らないソースには署名できない」。実行ファイルには検証可能な評判が要る（数値基準なし、裁量）。
  本家 #691 での報告は済み。2026-12-14 にメンテナーが「評判がまだ足りないので申請しない」と判断した。
  winget への登録とスターなど、評判の材料が揃うまで申請を勧めない（申請するかはメンテナーが決める）。
- **全メンバーが MFA**（GitHub と SignPath）。書き込み権限のある bot アカウントもメンバーに数える。
- **警告なしにシステム設定を変えない。** 自動起動の初期値オフは `test-installer.ps1` が強制。
  初回起動で作るスタートメニューのショートカットは README に明記している。
- **README の「Code signing policy」節**を消さない。承認されたら、帰属表記
  「Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)」
  に差し替える。承認前にこの表記を書くのは嘘になるので書かない。
- ダウンロードやリリースのページにも「Code signing policy」へのリンクを置く（Release ノートに入れる）。
- 署名は毎回手動承認。自分たちのソースから作ったものだけを署名する（同梱するのは良いが、他人のバイナリを署名しない）。
- 外部にデータを送る機能を足すなら、プライバシーポリシーを用意し、インストール時に表示し、無効化の選択肢を付ける。
  今の通信は Browse Plugins… を開いたときの GitHub からの取得だけ（ユーザーの操作が起点、テレメトリーなし。README の Privacy に記載）。
  それ以外の通信を足すときは README の文言を必ず見直し、方針としてメンテナーに確認する。

## 承認後の作業（まだやっていない）

- release.yml に SignPath の GitHub Action を足す。組織 ID、プロジェクト、署名ポリシー、API トークン（secrets）が要る。
- インストーラーは中の exe ごと署名し直せないので、二段にする。exe を署名 → その exe でインストーラーを作る → インストーラーを署名。

## 申請フォーム（signpath.org/apply、HubSpot フォーム。2026-12-11 に読み取り）

- **Download URL の欄の説明: 「このページに、プロジェクトが SignPath Foundation でコード署名していることが書かれていること」。**
  申請の時点で README と Release のノートを、SignPath を使う旨の書き方に変える必要がある。
- **Project Name の欄の説明: 「Google でこの名前を検索してプロジェクトがはっきり特定できること」。**
- **Reputation（必須）: メディア掲載、ブログ、ダウンロード数、GitHub のインサイト、コミュニティでの議論など。**
- その他の項目: Repository / Homepage / Privacy Policy / Wikipedia（任意）の URL、Tagline、Category（Productivity /
  Developer Tools など）、Description、Maintainer Type（Individual maintainer(s)）、Build System（GitHub Actions）、
  名前とメール（SignPath のアカウントになる）、Company Name（任意）、知ったきっかけ、行動規範と個人データ処理への同意。
- 名前・メールなど個人の項目はユーザー本人が記入する。代わりに入れない。
