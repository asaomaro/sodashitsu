# レビューガイド: ローカルGit閲覧

現在のPJの履歴・変更から差分を読み、元の端末へ戻るWeb/TUIの導線を追加した。Gitの実行と認証は既存Rust APIを使い、保存形式とHTTP契約は変更していない。

```mermaid
flowchart LR
  A[開封と選択の世代] --> B[上限付きGit読取り]
  B --> C[応答の型と対象を検査]
  C --> D[現在のPJとpaneのrunを再確認]
  D --> E[現在の選択だけに採用]
  A --> F[変更と閉鎖で未送信・実行中を失効]
  F --> E
```

- Web: `web/src/client.ts` のGit読取りと `currentPaneStatus`、`WorkspaceGit.vue` の世代付きread、`WorkspaceSession.vue` の開封・閉鎖のownerとfocus guardを確認する。閉鎖後の確認中に別操作へ移ってもフォーカスを奪わない。
- TUI: `crates/tui/src/view/tab/git.rs` の `Requests` が未送信要求と世代を所有する。HTTP実行中も管理WSを処理し、結果の採用前に現在のPJとrunを照合する。`connection/git.rs` は200停止と404・認証失敗を区別する。
- 入力: `input.rs`・`interactive.rs`・`view/tab.rs` のGit overlayと同一read内のキー列を確認する。退出時にdecoderを戻し、runが交代していれば現在の描画・明示再選択を経て入力する。
- 実測: `scripts/smoke --git-ui` は通常/部分PJの実TTY、待機・run交代・旧成功応答・raw入力の実TTY、配布Chromiumを起動する。raw受信0と閉鎖後のmarker、Git index/refs/filesの不変、旧コードの失敗を `test-result.md` に記録した。

取得済みのGit本文はlive feedではない。TUIでは読み取りのない間にrun交代直後の本文消去を行わず、読取りと退出時に照合する。停止paneのTUI実TTYは未実測で、状態照合はunit検証。範囲はLinuxローカルの通常認証であり、全Rust移行の完了を示さない。
