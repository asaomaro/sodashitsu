# レビューガイド — Webのペイン移動

## 重要ポイント
- `crates/server/src/runtime/http/pane_transfer.rs::capture` と `panes/pane_transfer.rs::capture_transfer_screen`: 通常Webのcookie/connectionと、同じownerで生成した元画面を照合する。TUIの既存move protocolは維持。
- `web/src/pane-transfer.ts`: RustのdigestをJSで再計算せず、表示projectionの構造比較と既存plan/Afterのecho照合を行う。
- `web/src/pane-transfer-operation.ts` と `WorkspaceSession.vue::applyTransfer,verifyTransfer,transferFinish`: 送信を同期予約し、閉鎖と送出済み記録を分ける。再接続後はVerifyで読み、古いplanを再Applyしない。選択/接続/描画/focusを確認して端末へ戻る。
- `PaneTransferDialog.vue`: 送信中も同じconfirm buttonを保ち、焦点を失わない。修正前に成功後のdialog残留を実観測し、同じbrowser期待で修正を確認した。確認段階への初期focusは同一dialog/段階/focus世代を照合しBackへ移す。

## 検証と限界
191 uniqueと最終candidate-v3の外部WT正式keyboard回帰と前回R2の影響外2case。詳しいAC、実行履歴と範囲は[test-result](test-result.md)、[acceptance-scope](acceptance-scope.md)。既存model/拡張/他OSの新しい受入は主張しない。
