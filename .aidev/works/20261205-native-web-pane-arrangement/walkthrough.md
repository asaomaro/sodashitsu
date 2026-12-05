# レビューガイド — 同タブの端末配置

通常Webで入替え/辺移動/明示置換を完了できるよう既存ownerを公開する。配置domainとPTY停止/保存は変更していない。

```mermaid
flowchart LR
  Vue --> Screen[既存screen read]
  Screen --> Begin --> Prepare --> Confirm[独立した確定]
  Confirm --> Apply
  Apply -->|応答不明| Keep[ページ内の一件を保持]
  Keep --> Verify[現在の接続で旧Afterを照合]
  Apply --> Restore[After・view・runを照合]
  Verify --> Restore
  Restore --> Focus[現在の同sourceへ入力/停止見出し]
```

- server `runtime/http.rs` / `http/pane_arrangement.rs` / `panes/pane_arrangement.rs`: 既存入口とnormal grant境界。TUIと固定bridgeの限定試験3件。
- `web/src/pane-arrangement.ts`: current DTO、peer葉順、Begin/Prepare/Apply/Verify、Replaceで新可視となる既知survivor。
- `WorkspaceSession.vue`: 既存CAS/通信/描画を再利用。結果不明でApplyを再送せず、古い接続の観測を捨てunknownへ戻す。focusは選択/要求/接続/view/runと利用者のfocus世代を再照合する。
- `PaneArrangementDialog.vue`: heading→Back、確認/Verifyのfocused DOMを送信/照合中も保持。閉鎖時の自分のDOM除去だけをbodyへのfocus移動として許す。
- browser4件: raw失敗/候補/対象HEADと最終判定はtest-result.md、範囲はacceptance-scope.md。
