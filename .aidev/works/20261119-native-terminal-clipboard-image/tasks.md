# 作業計画 — 端末のクリップボード画像

- [ ] T1: 画像種別・検証、保存名とパス、期限と容量の規則を定義する。
  対象: `crates/server/src/runtime/clipboard_images/` の純粋な境界型、必要なサーバー登録。単体試験。
  依存: なし
  AC: AC1, AC3
  点検: MIMEとmagic、本文とID、正常・制御文字・上限。
  検証: 対応4形式・不一致、空・切り詰め、パスや表示名の制限、回収の順と上限。
- [ ] T2: 実runの資格と非公開の保存、終了を結線する。
  対象: `crates/server/src/runtime/{clipboard_images,http,panes,storage}` と必要なpersistenceの補完、実HTTP・PTY試験。
  依存: T1
  AC: AC1, AC2, AC3, AC5
  点検: 資格・所有・置換と途中終了、確定効果、容量と回収。
  検証: 根・ファイル差し替え、非公開0700/0600、終了・接続とrun変更、実HTTPの承認付き送信。
- [ ] T3: Vueの通常貼り付け、キーと順序を現在の端末に接続する。
  対象: `web/src/{client,keyboard}.ts`、端末部品、単体とブラウザー試験。
  依存: T1, T2
  AC: AC1, AC2, AC4, AC5
  点検: スコープ、IME、遅い応答、入力キュー、再送しないこと。
  検証: 実ClipboardEvent、画像・テキスト両方、並行キー、別ペインへの切替、実PTY。
- [ ] T4: 配布用で実際に貼り付けて検証し文書を更新する。
  対象: 隔離End-to-End、恒久smoke、利用手順、検証資料。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 全体点検にまとめる。
  検証: 画像4形式の実保存とCLIへのパス、順序、停止と失効、上限、負対照、独立レビュー。
