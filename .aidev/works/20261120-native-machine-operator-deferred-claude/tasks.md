# タスク · 長く待機したClaude Codeへの追加指示

- [x] T1: 長時間待機後の実Claude Codeの空欄を既存の画面判定に加える。
  対象: crates/agent-observation/src/detect.rs と detect/tests.rs。
  依存: なし
  AC: AC1, AC2
  点検: 実画面で確認した一行に限定し、旧形と未知の表示の扱いを独立点検する。
  検証: 実VTで非改行空白とナビゲーションなしの厳密なフッターを再現する。下書きと任意の末尾を拒否する。追加形を外した実装で正例が落ちることを確認する。
- [x] T2: 公式候補を共有二枠の保持観測へつなぎ、前面と表示が現在のときだけ追加入力を許可する。
  対象: crates/protocol/src/agent_report.rs、crates/agent-observation/src/tracker.rs、crates/server/src/runtime/{agents,panes,operator_requests/machine}、crates/pty/src。
  依存: T1
  AC: AC1, AC2, AC3
  点検: 候補消費、保持認可、実PTYの本文とEnterの物理順序、通常の観測との上限共有を独立点検する。
  検証: 前面・会話・公式候補の不一致を拒否する。予約後の画面更新や本文前の認可失効では実PTYのゼロバイトと未送信を照合し、本文を確認してから認可または手入力で失効させた場合はEnter無しと同じ指示IDの結果不明を照合する。通常観測の物理処理で二枠を占有して第三の遅延観測を退け、候補なしと消費済みでは観測回数が増えないことも検査する。保持認可の時刻・期限の不変と従来の短時間窓を検証する。
- [x] T3: 実Claude Codeと実OpenSSHで両SDKの長時間待機を受け入れる。
  対象: scripts/smoke_machine_operator_real_input.py、scripts/smoke、docs/{agent-reports,operator-requests}.md。
  依存: T2
  AC: AC1, AC2, AC3
  検証: 両SDKの専用HOMEとループバックモデルを使い、初回応答表示と各runの公式通知を確認する。各SDKは各runの通知から17秒以上経過し、元の10分の登録・保持ログイン・回線が有効な間にBで指示を登録する。固定Bの原文とAの保存本文、実モデルの最新ユーザー入力一回と同じ指示IDのsentを照合する。同じ指示ファイルの再受付でIDとsentが変わらずモデル入力が増えないことも確認する。同条件の旧版失敗を記録し、既存の短時間の実入力試験を再実行する。
