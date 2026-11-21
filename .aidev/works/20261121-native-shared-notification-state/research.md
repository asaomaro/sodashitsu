# 調査 · 通知の先送りと対応済み

## 固定実装の観察

TypeScript参照は `176b20258b2082fa92b70abebc07e08e3023caef`。検証は現在のRust作業ブランチで行う。

- `packages/server/src/notify/SharedNotifications.ts::state/update` は最後の512件と確定時刻から7日未満の条件を共通に用いる。更新は同じ通知キーで以前の行を外し、決定を末尾に追加して保存、確定後に変更通知を送る。先に対応済みになった行は、後から先送りでも対応済みを維持する。
- `packages/client-core/src/notify/policy.ts::notifyKeyOf/snapshotKeys` は入力待ちと完了を別の鍵にする。入力待ちはエージェントのインスタンスと状態遷移、完了は正の完了シーケンスから特定する。ペインの存在や終了だけで完了の鍵を生成しない。 `packages/web/src/notify/NotificationController.ts` と `packages/tui/src/notify/NotificationController.ts` は同じ取得、更新、変更通知を使う。
- `packages/protocol/src/notifications.ts` の一行には通知キー・ペイン・判断・確定時刻がある。保存期間は両判断に共通。本文、要約、利用者の音・OS配信の設定は別の処理。

## Rustの実入力と区別

- `crates/sodactl/src/agent_hook.rs::parse_hook` は実Claude Codeの `Notification/idle_prompt` を `InputActivity::Waiting` に変換する。ペイン内資格と現在runの検証は `crates/server/src/runtime/panes/hub.rs::invocation` と `crates/protocol/src/agent_report.rs::Reports::apply` を通る。会話識別子の不一致は拒否する。実入力のfixtureは `crates/server/src/runtime/panes/prompt_input/scheduled_tests.rs` と `scripts/smoke_agent_extra_detection.py` にある。
- `Reports::mark_waiting` はClaudeの同じ入力待ちの報告でも送信資格の世代と単調時刻を更新する。通知の同一性は入力許可の15秒と別の概念。通知の鍵は同じ連続待機で維持する。 `Hub` の入力受付による `clear_input_waiting`、`InputActivity::Resumed`、エージェント会話・runの交代を調べ、実際に待機を離れた時点を再通知の境界に使う。
- Codexの `CodexTurnActivity::Stopped` は次の入力が許されるかを調べるための観察候補。作業完了または人の判断待ちの分類を表していない。現行の `State::Ended` は会話の終了で、通知の完了シーケンスを表さない。Claude Codeの確認可能な入力待ちを最初に扱う。Codexほかの完了・入力待ちの対象は、同じ意味を持つ実入力を確認して後続で追加する。

## 実装と検証のアンカー

- A1 · `agent_report.rs::Reports` と `panes/hub.rs` の報告受理・入力受付・run所有。現在の通知を発行するサーバー側の情報をここから得る。認証済み要求では `panes/BindingScope` と現在のWS資格の境界を調べる。
- A2 · `runtime/schedules/store.rs::Store::publish` と `runtime/storage.rs::StateFiles::save_schedules` は一人の書き手、終了まで残る保存、確定済みの読み取りを扱う。Rustの `sodashitsu_persist::atomic::PreparedWrite` を使う。保存を先送りするビジーループを追加せず、更新の枠と待ち時間の上限、同じ通知への競合、確定後のエラー分類を設計で決める。
- A3 · `runtime/ws.rs` と `runtime/questions.rs` の認証済み購読、現在の世代、切断時の受信解除を参照する。通知状態については保持件数を用いて最大フレームを測り、接続あたりの保留を制限する。既存の隔離WebSocket・実PTYのログインfixtureで2接続、更新失敗、再起動を検証する。
