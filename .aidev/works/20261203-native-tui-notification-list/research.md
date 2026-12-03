# 調査：通常TUIでワークスペースをまたいで未処理の通知を見返す

[要件](requirements.md)に対する変更前の調査。固定TypeScriptの通知の意味、Rustの現在通知・共有判断・端末復帰の境界は主担当が一次コードを直読して確認した。以下ではその結果と、文書作成時に探索した画面の比較・検証入口を区別する。

## 調査の問い

- Q1 — 固定参照の端末版で「通知履歴」は何を表示するか。現行Rustとの差はどこか。
- Q2 — ワークスペースをまたぐ場合も、現在の実行、通知の有効性、資格、共有判断をどこで確認できるか。数と出力の限界は何か。
- Q3 — 種別、時刻、所属、同期状態をどの情報から表示できるか。既存の一覧画面とどう操作を揃えられるか。
- Q4 — 別ワークスペースの同じ実行を開く経路と、入力再開の検証に何を再利用できるか。

## 判明した事実

- F1（Q1、主担当の一次照合） 固定TypeScriptのH29e/fは端末版のキーを「未処理の知らせ」に割り当てる。`NotificationList` は最大8件のキューを逆順に表示し、発生からの時間を示す。`focusNotification` はワークスペース・タブをまたいで対象を選び、`dismiss` と同様に行をキューから除去して共有に反映する。共有判断から復元する際は現状と突き合わせ、`resetForMachineSwitch` では旧機器のキューと遅延判定を破棄する。固定版のブラウザー履歴はH29fに別記される。 [対応表H29e/f](/workspaces/sodashitsu-main-live-assistant-agents/docs/tui-parity.md#L79) [NotificationList](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/NotificationList.ts#L46) [NotificationController](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/notify/NotificationController.ts#L62) [キューの上限](/workspaces/sodashitsu-main-live-assistant-agents/packages/client-core/src/notify/policy.ts#L115)
- F2（Q1、Q2、主担当の一次照合） Rustの `Waiting` は現ワークスペースの `Selection` と一つの購読IDを持ち、対象外の購読と古いrevisionを拒否する。`TabConnection::inherit_waiting` は新しい購読を作り、判断の状態を引き継ぐ。`visible_waiting_rows` は現在通知から共有対応済みを除く。`Decisions` は単一の更新要求と確定した更新の再照会を追い、結果不明の更新を自動再送しない。 `Snapshot::decision_for` は完全な通知と対象の一致を使う。 [Waiting](../../../crates/tui/src/connection/tab/waiting.rs) [引継ぎと表示対象](../../../crates/tui/src/connection/tab.rs#L869) [Decisions](../../../crates/tui/src/connection/tab/waiting/decisions.rs) [共有判断の型](../../../crates/protocol/src/notifications.rs)
- F3（Q2、主担当の一次照合） `live::Selection` と `Snapshot` は一つのワークスペースに限り、最大64行で、同一のペインや通知IDの重複も拒否する。サーバーの `Live` は一つの物理管理WSに購読を一つ所有する。購読の置換で旧初回要求を取り消し、破棄時にadmissionを閉じる。調査・送信は4秒の期限に従い、`queue_live_notices` が通知の証跡を送信キューの受理直前に確認する。 [通知の現行型](../../../crates/protocol/src/notifications/live.rs#L10) [WSの購読](../../../crates/server/src/runtime/ws/notifications/live.rs#L41) [期限](../../../crates/server/src/runtime/ws/notifications.rs#L24) [送信境界](../../../crates/server/src/runtime/ws/publication.rs#L268)
- F4（Q2、主担当の一次照合） `NoticeChanges` はワークスペースをキーに弱参照でwatch送信元を管理し、`WorkspaceChanges::advance` が古い世代を閉じる。現行の通知変更全体を示す共通世代は確認できなかった。 `Hub::live_notice_lookup` は指定ワークスペース一つで端末実行を調べる。 `ObservedLiveNotices::publish` は構成の版、資格と接続・所属、受付の有効性、各行の実行と通知、変更世代、期限を照合した範囲で送信を受理する。 [変更世代](../../../crates/server/src/runtime/panes/notifications.rs#L393) [現行通知の探索](../../../crates/server/src/runtime/panes/hub.rs#L2627) [送信の証跡](../../../crates/server/src/runtime/panes/notifications.rs#L1230)
- F5（Q2、Q3、主担当の一次照合） 現行の完了は通常の接続に限って公開し、完了の物理証跡を検査する。証跡が失効した完了は外れ、一時的に確認できない場合は既知の行を保持し、利用者の操作時に改めて確認する。入力待ち・完了の発生時刻には `occurred_at` がある。入力待ちは時刻を確定できない場合もあり、共有判断の時刻や取得時刻は通知の発生時刻を示さない。 [完了の境界](../../../crates/server/src/runtime/panes/hub.rs#L2659) [通知の発生時刻](../../../crates/server/src/runtime/panes/notifications.rs#L292) [対象操作の確認](../../../crates/server/src/runtime/ws/notifications.rs#L341)
- F6（Q2、主担当の一次照合） `validate::snapshot` は全ワークスペースで一つの `pane_count` に各タブのペインを加算し、合計が `MAX_PANES = 64` を超えると拒否する。ワークスペースにはタブがあり、各タブにはペインがある。現在の通知を1ペインにつき最大1件とする現行契約では、同じ機器の全ワークスペースから得られる行も最大64件になる。`MAX_ENTITIES = 8192` はコレクションや検証上のID集合の上限、512は共有判断の保存件数の上限。 [ペイン上限の定義](../../../crates/domain/src/lib.rs#L15) [全ワークスペースの検証](../../../crates/domain/src/validate.rs#L78) [ペインの加算と拒否](../../../crates/domain/src/validate.rs#L113) [通知の重複拒否](../../../crates/protocol/src/notifications/live.rs#L59) [共有判断の上限](../../../crates/protocol/src/notifications.rs#L15)
- F7（Q3、Q4、主担当の一次照合） `show_waiting` は通常端末への入力を止めて既存の一覧を描画し、選択した完全な `LiveNotice` を操作に使う。 `Endpoint::open_waiting_notice` は通知のワークスペースとペインからタブを解決し、同じrunを要求する。表示後は、通知ID付きのフォーカス保存、現在の通知とrunの照合を経て通常入力に戻る。先に失効が確認されると元の表示へ戻す。現在のラベルは `waiting::labels` が現ワークスペースの構成から取得する。 [一覧と移動](../../../crates/tui/src/view/tab.rs#L3022) [移動先の照合](../../../crates/tui/src/connection/tab.rs#L670) [描画後の確認](../../../crates/tui/src/view/tab.rs#L4122) [ラベル](../../../crates/tui/src/connection/tab/waiting.rs#L20)

### 一覧の操作を比較する（文書作成時の探索）

| 既存の画面 | 開く・閉じる | 確定・取消 | キーボードとフォーカス | この画面への含意 |
| --- | --- | --- | --- | --- |
| Rustの通知一覧 | `Ctrl+B`、`Shift+O` で開き、`Esc` で元の端末へ戻る | `Enter` で有効な対象へ、`d` で先送り、`r` で対応済み | 上下・ページ移動で選択し、一覧中は通常入力を止める。移動後は対象runの描画と確認を待つ。 | 利用者がすでに知っている入口、判断、入力の境界を継承できる。 [WaitingView](../../../crates/tui/src/view/tab/waiting.rs) [show_waiting](../../../crates/tui/src/view/tab.rs#L3022) |
| RustのGit一覧・会話履歴 | 端末から専用一覧へ入り、`Esc` で一段戻るか端末を復帰させる | Gitの `Enter` は差分を開く。会話履歴の `Space` は再開の入口で、待機中の `Esc` でも取り消せる | 一覧のキーを端末入力と分ける。Gitは所属・接続変化を検出する。会話履歴は取得中、一部、空を区別し、選択と案内を画面内に置く。 | 狭い端末での案内と部分表示の参考になる。通知は更新で行が動くため、既存通知一覧と同じ識別子で選択を維持できる。 [GitView](../../../crates/tui/src/view/tab/git.rs#L104) [Gitの所有](../../../crates/tui/src/view/tab/git.rs#L572) [HistoryView](../../../crates/tui/src/view/tab/history.rs#L46) [会話履歴の開閉](../../../crates/tui/src/view/tab/history.rs#L636) |
| 固定TypeScriptの通知一覧 | 既存の通知操作で開き、`Esc` で元の画面へ | `Enter` またはクリックで対象へ。`Delete`、`Backspace`、`d` で一覧から外す | 上下キーで行を選択。画面の高さに応じたスクロール、通知の種類と相対時刻を表示する。 | 対象の識別と発生順は参考になる。`d` の役割がRustと異なるため、今回の要件はRustの先送り操作を保ち、対応済みの `Delete` と区別する。 [キーの割当て](/workspaces/sodashitsu-main-live-assistant-agents/docs/tui-parity.md#L79) [NotificationList](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/NotificationList.ts#L46) |

## 影響範囲

- 通常のローカルTUIの一覧取得、表示、共有判断の照合と移動が対象。比較・回帰の対象は、通常画面の現ワークスペースの件数、VueとSSHの既存購読、ローカル完了の公開境界。 [対象範囲とAC5](requirements.md#スコープ) [現行の表示](../../../docs/tui.md#入力待ちの件数を見る) [接続による公開条件](../../../crates/server/src/runtime/panes/hub.rs#L2659)
- 検証では既存の実TTY一覧・共有判断と、実Codexの隔離モデルによる完了投影を起点にできる。以前の受入は現在の一覧・共有状態・端末復帰を確認済みで、他ワークスペースの通知からの移動と認証失効は今回の対象に合わせて観測する。 [共有判断の旧調査](../20261123-native-tui-waiting-decisions/research.md) [実TTY一覧](../../../scripts/smoke_terminal_waiting_list.py) [実TTY共有判断](../../../scripts/smoke_terminal_waiting_decisions.py) [完了投影](../../../scripts/smoke_ssh_notification_projection.py)

## 実現性 / リスク

- 既存の通知型、購読、共有判断、実行照合を起点とする経路を確認した。新規依存を要する箇所は今回の調査では見つかっていない。採用する方式と依存は設計で確認する。 [通知型](../../../crates/protocol/src/notifications/live.rs) [対象への移動](../../../crates/tui/src/connection/tab.rs#L573)
- ワークスペース数だけwatchを複製すると接続ごとの管理量が増える。全ペインの走査は64件に収まるが、通知のないペインで新しい通知が発生する可能性があるため、既に出力候補に入っている行だけの再照合では一覧全体の現行性を示せない。これは現行の単一ワークスペース世代と全体のペイン上限から導く設計上の注意である。 [現行の走査](../../../crates/server/src/runtime/panes/hub.rs#L2627) [現行の変更世代](../../../crates/server/src/runtime/panes/notifications.rs#L393) [全体のペイン上限](../../../crates/domain/src/validate.rs#L122)

## 実装アンカー

- A1 — 取得の入口と応答の所有。 `crates/protocol/src/notifications/live.rs::Selection/Snapshot`、`crates/server/src/runtime/ws/notifications/live.rs::Live::{subscribe,receive,deliver}`。 [現行形式](../../../crates/protocol/src/notifications/live.rs) [購読](../../../crates/server/src/runtime/ws/notifications/live.rs)
- A2 — 現在の通知と送信の再照合。 `crates/server/src/runtime/panes/hub.rs::live_notice_lookup`、`panes/notifications.rs::WorkspaceChanges::advance` と `ObservedLiveNotices::publish`、`ws/publication.rs::queue_live_notices`。 `crates/domain/src/validate.rs::snapshot` の全ワークスペース共通の `pane_count` が候補の上限64件の根拠。 [探索](../../../crates/server/src/runtime/panes/hub.rs#L2627) [通知の証跡](../../../crates/server/src/runtime/panes/notifications.rs#L1230) [送信](../../../crates/server/src/runtime/ws/publication.rs#L268) [構成が許す総ペイン数](../../../crates/domain/src/validate.rs#L122)
- A3 — 既存一覧・共有判断とキー。 `crates/tui/src/connection/tab.rs::{enable_waiting,inherit_waiting,visible_waiting_rows}`、`connection/tab/waiting/decisions.rs::Decisions`、`view/tab/waiting.rs::WaitingView`、`input.rs::route_key`。 [接続](../../../crates/tui/src/connection/tab.rs#L869) [判断](../../../crates/tui/src/connection/tab/waiting/decisions.rs) [表示](../../../crates/tui/src/view/tab/waiting.rs) [キー](../../../crates/tui/src/input.rs#L749)
- A4 — 画面移動と入力復帰。 `crates/tui/src/connection/tab.rs::Endpoint::open_tab` の `TabRequest::Waiting`、`crates/tui/src/view/tab.rs::{show_waiting,open_waiting}` と描画後の `focus_waiting_notice`。 [移動先](../../../crates/tui/src/connection/tab.rs#L670) [一覧からの移動](../../../crates/tui/src/view/tab.rs#L3097) [確認](../../../crates/tui/src/view/tab.rs#L4122)
- A5 — 手元の通常入口を見分ける既存条件。 `crates/tui/src/connection/machine.rs::Endpoint::supports_machine_selection` はローカルの接続情報があり、現在の遠隔接続がないことを確認する。横断一覧に用いる入口条件の手掛かりになる。 [既存条件](../../../crates/tui/src/connection/machine.rs#L218)

## 実装時の注意

- 一覧候補の観測と対象を開く時点には間隔がある。別ワークスペースから来た行でも、対象の確認は現行のワークスペース・ペイン・run・通知IDに基づく。以前の画面、同名、同じ位置の行、共有判断の写しを現在の証明として扱わない。 [移動先の照合](../../../crates/tui/src/connection/tab.rs#L670) [描画後の確認](../../../crates/tui/src/view/tab.rs#L4122)
- 現行の購読は単一ワークスペースに形と更新世代を結びつけている。Vue・SSH側の既存購読と、リモートに完了を投影しない制限を回帰として確認する。 [現行形式](../../../crates/protocol/src/notifications/live.rs) [ローカル完了の公開条件](../../../crates/server/src/runtime/panes/hub.rs#L2659)
- `RunSendGate` はミューテックスを使う。`WaitingNotice::{write_and_retire,retire}` は通知ゲートを解放してから変更世代を進める。共通世代を設ける場合も、送信時の構成・認証・run・通知と逆順でロックしないよう設計する。 [ゲート](../../../crates/server/src/runtime/lifecycle.rs#L14) [現行の失効順序](../../../crates/server/src/runtime/panes/notifications.rs#L351) [送信の確認順序](../../../crates/server/src/runtime/panes/notifications.rs#L1253)
- 判断の応答が途切れた場合は、既存の確定待ち・再照会を起点にする。発生時刻が不明な行を保存時刻で補うと、通知と判断の違いが一覧から読めなくなる。 [判断の再照会](../../../crates/tui/src/connection/tab/waiting/decisions.rs) [発生時刻](../../../crates/server/src/runtime/panes/notifications.rs#L292)

## design への申し送り

- 認証済みのローカル通常TUIに出す現在通知の集め方、構成と通知の変更を捉える世代、購読の期限・所有、送信時点の再照合を決める。複数ワークスペース向けの具体的なwatch構造は未決定。
- 比較する案の一つは、今の件数用購読を使い続け、一覧を開いている間だけ同じ管理WSに横断一覧の購読を一つ追加する方式。複数の更新を最新の状態にまとめ、一覧を閉じる際に所有を失効させる。全体の変更世代を追加する場合は、既存世代とのロック順、閉じた後の回収、一覧を使わない接続の負荷を確認する。 [現行の購読](../../../crates/server/src/runtime/ws/notifications/live.rs) [現行の変更世代](../../../crates/server/src/runtime/panes/notifications.rs#L393)
- 最大64件の現在通知を全て取得する案なら、通常の一覧で順位を基準に行を切り詰める処理は不要になる。65件を拒否する受信境界と、同期失敗や一部だけを確認できた状態の表示は設計で定める。名前は既存の構成から現在ラベルと識別子を取る案を検討する。通知の通信形式には識別に必要な値を使い、名前の長さを通知応答の上限と切り離せる。同時刻・時刻不明の並び、狭幅での識別、現ワークスペースの件数との違いも設計で扱う。 [既存ラベルの取得](../../../crates/tui/src/connection/tab/waiting.rs#L20) [64件の根拠](../../../crates/domain/src/validate.rs#L122)
- 実PTYでの横断移動、同一PID、認証失効、旧WSの遅延、通知の取り下げ、描画確認前の入力をどう観測するかを確定する。既存の外部作業ツリーでの試験と、故意に保護を外した負対照で検証できる範囲を定める。 [受入条件](requirements.md#完了条件受け入れ基準) [実TTY共有判断](../../../scripts/smoke_terminal_waiting_decisions.py)
