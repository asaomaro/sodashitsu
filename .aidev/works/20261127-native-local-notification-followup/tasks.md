# タスク · 入力待ち・完了の通知を受け、あとから対象ペインに戻る

## 実装方針

[要件](requirements.md)、[設計](design.md)、[判断](decisions.md)を一つのworkで扱う。発行から現行対象への復帰までを共用する。観測・状態・公開・移動の所有を変えるタスクは独立点検を掛け、作業ごとに検証してローカルコミットする。

## 作業順序とテスト方針

下の `依存:` に従う。固定配布版は作業フォルダ外で隔離起動し、固定実Codexの隔離モデルfixture、合成フック、実PTY、Chromium、外側TTY、既存の隔離GTKを使う。配布版で通知の発行・判断・描画・実入力をUUIDごとに結び付ける。 [ブラウザー観測](../../conventions/e2e-observe-browser.md) [負の対照](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 現行のCodex報告に通知候補の物理的な所有を結び付ける。
      対象: `crates/protocol/src/agent_report.rs`、`crates/server/src/runtime/pane_invocation.rs`、`runtime/panes/hub.rs` と `panes/notifications.rs`。根拠 R3、R4。
      依存: なし
      AC: AC1
      点検: Submitted・Stopped・Continuedでpeerの物理前面と同じrun・会話・turnを照合する。報告の重複・別プロセス、認証済みの現行turnのContinuedによる候補の即時取消と公開済み通知への失効要求を独立点検する。Continuedの独立した物理証明が取れない場合も、同じturnの候補取消と失効要求が行われることを確認する。公開済みUUIDの実際の失効はT3が所有する。Claude待機と従来の報告経路も確認する。
- [ ] T2: 固定実Codexの計測を根拠に、一回の有界PTY確認から完了を確定する。
      対象: `crates/server/src/runtime/panes/prompt_input.rs`、`panes/owner/observation.rs`、`runtime/agents/resources.rs`、`scripts/smoke_machine_operator_real_input.py`。根拠 R4、設計「一回の実PTY確認」。
      依存: T1
      AC: AC1, AC4
      点検: 固定実CodexのStop受理から空欄までの計測、同じ物理像、現行wait・read枠、枠超過と回収、待機中・観測受付中の取消と公開前再照合を独立点検する。繰り返し照会は0。
- [ ] T3: 現在の通知と共有判断をローカルの完了まで結線する。
      対象: `crates/protocol/src/notifications.rs` と `notifications/live.rs`、`crates/server/src/runtime/notifications.rs`、`runtime/ws/notifications.rs` と `notifications/live.rs`。根拠 R2〜R4。
      依存: T1, T2
      AC: AC1, AC3, AC4
      点検: アタッチで全live・current・confirm_open・共有state/subscribe/changed・updateを待機に限定する。T1の失効要求を受け、公開済みの該当UUIDの操作ゲートと公開を実際に失効させる。ローカルの現在確認・開く操作・判断更新では、要求時の物理前面を採用済み報告元と照合し、公開・保存確定時にも確認する。実プロセスの終了・交代が確定した場合は該当UUIDを失効させ、一時的に証明できない場合は履歴を保持したまま操作を停止する。同じUUIDの失効、後着の先送り、旧runと認証失効を含め、これらの実装と省略時の挙動を独立点検する。
- [ ] T4: 配布Vueで通知を見送り、あとから機器・workspace別の履歴で対応できるようにする。
      対象: `web/src/client.ts`、`notifications.ts`、`notification-delivery.ts`、`components/NotificationToasts.vue`、`components/WorkspaceNotifications.vue` と `WorkspaceSession.vue`、`web/tests/notifications.spec.ts`。根拠 R1〜R4。
      依存: T3
      AC: AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4
      点検: 対象となる正確なrunの購読・描画を、選択・フォーカス・入力を確定せずに仮準備する。準備後に同じ物理管理WSで最後の `notification_confirm_open` を送り、受理済みの失効を先に反映し、応答と通知・run・選択・接続を照合してから選択・フォーカス・入力を確定する。発生時刻、現在性不明と真の除去、既知・未見で再接続初期同期の再配送0、共有判断と画面内履歴の区別、現行設定と許可、旧応答の破棄を独立点検する。
- [ ] T5: 通常TUIとGTKで既存の通知一覧・共有判断・対象移動を完了通知にも使えるようにする。
      対象: `crates/tui/src/view/tab/waiting.rs` と `view/tab.rs`、`crates/desktop-assistant/src/notices.rs` と `main.rs`。根拠 R2〜R4。
      依存: T3
      AC: AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4
      点検: confirm_open、TUIの入力許可までの通知/run照合、GTKの引渡し前の通知失効と引渡し後のrun交代、入力待ちの既存操作を独立点検する。
- [ ] T6: 固定配布版の結合試験を登録し、利用手順と親へ渡す証跡を残す。
      対象: `scripts/smoke`、`scripts/smoke_notification_state.py`、`scripts/smoke_terminal_waiting_decisions.py`、`scripts/smoke_desktop_notice_open.py` と配布Vueの通知試験、`docs/agent-reports.md` と `docs/tui.md`。根拠 R1〜R5。
      依存: T1, T2, T3, T4, T5
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4
      点検: 固定実Codexの空欄到達、待機と受付中の取消、別runへの誤入力0、既知と未見の再接続初期同期、実SSHの待機とローカル完了の投影拒否を観測する。Vueで正確な対象runを仮準備した後に最後の `notification_confirm_open` の応答公開を保留し、同じrunのContinuedで通知を失効させる。応答の保留解除後も子の選択、フォーカス移動、PTY入力、共有判断更新の副作用がすべて0であることを確認し、同じ経路の正常時には対象へ一度だけ移動して入力できることを観測する。物理報告照合・同一UUIDの失効・run照合を除いた対照で退行を再現する。codingで試験入口を登録し、固定候補の証跡をtestと独立最終レビューへ渡す。
