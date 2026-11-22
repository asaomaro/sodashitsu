# タスク · デスクトップ通知の共有判断

共有状態のワイヤー、接続内の初回待ち、通知の対象照合を個別点検する。画面と実機試験は全体レビューで照合する。各タスクをローカルにコミットする。

- [x] T1 · 共有判断の現行プロトコルをRustクライアントから検証する。
      対象: `crates/protocol/src/notifications.rs`
      依存: なし
      AC: AC1, AC2
      既存のRecordと検証を再利用し、初回応答と配信の形、上限、revision、対象を照合する。

- [x] T2 · 一つの接続でliveと共有判断を合わせて表示状態を作る。
      対象: `crates/desktop-assistant/src/notices.rs`、`crates/desktop-assistant/src/main.rs`
      依存: T1
      AC: AC1, AC2, AC3
      現在の認証済み接続に2種類の購読を置き、古い結果や他の対象を除いて完全な表示を公開する。

- [x] T3 · 待機と先送りをGTK、実PTY、配布Vueで検証する。
      対象: ネイティブ通知のスモーク、配布VueのE2E、利用文書
      依存: T2
      AC: AC1, AC2, AC3
      通常のWeb操作を用い、現在の通知の状態が両方の画面に反映されることを確認する。
