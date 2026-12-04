# レビューガイド: 会話別メモと ToDo

対象は base `c9159def` 以降。同じ会話で保存したメモを Web・通常端末版・読み取り CLI で共有し、エージェントの記録にある最新 ToDo を参照する。通常端末版の二入口は引数なしと `--state-dir` である。

## 保存と対象の所有

`crates/server/src/runtime/session_tools.rs` は会話種別と session ID を保存キーにし、note の UUID と版で更新を照合する。run と report revision は保存キーに含めず、実処理の権限確認に使う。受理した変更は server が所有し、元ソケットの切断だけでは取り消さない。既存の `PreparedWrite` と `BindingScope::publish_report_for_session` の中で実 rename を承認し、置換前の拒否と置換後の結果不明を分ける。

`runtime/ws/conversation.rs` の通常管理入口と `runtime/pane_invocation/session_tools.rs` の自ペイン入口は同じ DTO を返す。自ペインには読み取り二操作だけを許し、応答の実公開まで既存 proof を保持する。watch は接続一枠とし、同 ID の置換では完了通知待ちも容量判定に含める。

## 記録と画面

`crates/agent-usage/src/source/todos.rs` は既存の checked record reader を使い、Claude・Codex・Copilot の明示操作と標準 Claude task を判読する。最新の明示空、壊れた最新操作、一部だけ読める結果を区別し、子記録で親一覧を置換しない。原記録への書き込みはない。

`web/src/components/SessionTools.vue` と `crates/tui/src/view/tab/session_tools.rs` は元対象の下書きを保持し、失効後の古い一覧や書込権限を使わない。Web の結果不明は保存・削除の控えを保持し、利用者の再読込で同じ対象を新しい接続から確認する。現在の一覧を採用するまでは読み取り専用であり、自動再送しない。

## 最終点検で確認する修正

- 満杯の watch registry で、ready queue にある同 ID を置換できること。
- 未編集メモの削除が結果不明になっても、元の対象・内容・ID を照合用に保持すること。
- Web の新接続での明示照合が旧書込権限や自動再送を復活させないこと。
- TUI の本文 editor でも保存状態と確認文が見え、unknown / retired を Saved としないこと。
- 正式 TTY fixture が本文と一覧の表示差、削除完了、通常入力の ACK 復帰を実描画と私有 actor の受信で確認すること。

変更箇所に対応した限定試験と、コミット済み外部 worktree の正式実行は `test-result.md` に記録する。過去の失敗は修正前の生出力として残している。旧版の設定・保存形式の互換処理は実装しない。
