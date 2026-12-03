# タスク：通常TUIでワークスペースをまたいで未処理の通知を見返す

## 実装方針

現機器の複数ワークスペースから通知を見返し、共有判断を行い、元の実行へ戻る経路を一つのworkで受け入れる。購読の供給、通常TUIの操作、実PTYでの結合検証を三つのタスクに置く。単独で利用者の操作を完結できる部分がないため、別のsubtaskには分けない。 [要件](requirements.md) [調査](research.md) [設計](design.md)

## 作業順序と依存関係

下の `依存:` に従う。主担当が一次資料との照合、対象ソースの固定、実行検証、aidevの記録、チェックの更新、タスクごとのコミットと作業ブランチへのpushを担う。実装担当は割り当てられた差分と試験の準備までを行い、主担当の検証を並行して実行しない。製品コードはT1・T2で扱う。T3の結合中に修正が必要になった場合は該当タスクへ戻し、その変更を再検証し、独立点検を掛ける。 [PJの進め方](../../../AGENTS.md)

## リスク / 留意点

- 横断購読の開始から解除までを一つの管理WSに結び付ける。新着・取り下げ・構成変更で古い候補が公開される競合と、解除・失効後の遅延フレームを分けて扱う。全64件の取得と上限違反の拒否を確認し、一覧を閉じた後の横断走査を止める。認証済みの通常接続の条件と、Vue・SSHの既存購読範囲を保つ。 [調査 F3〜F6](research.md#判明した事実)
- 描画済みの行に選択を束縛し、消失後の別行への確定や、同じ位置にある別の実行への入力を防ぐ。共有判断の再照会と画面取消を分ける。`Enter` は移動のみで、描画・ACK・通知確認が済むまで通常入力を止める。 [調査 F7](research.md#判明した事実) [TUIの設計](design.md#tuiの一覧と共有判断)

## テスト方針

- 主担当が編集を凍結してから、既存release targetで `cargo fmt -- --check` と変更範囲の `cargo test --release --locked` を実行する。T1は `sodashitsu-protocol` の関連試験と `sodashitsu-server` の関連releaseライブラリ試験、T2は `sodashitsu-tui` の関連release試験を行う。T2の候補確定後に通常の `soda` と `sodactl` を一度まとめてビルドし、T3の正例と再実行に同じ固定ペアを使う。実製品コードを修正した場合は影響範囲を検証し、新しい候補を固定する。スイートの重複実行と別の全量targetの増設を避け、通過件数は重複を除いて記録する。 [PJの検証条件](../../../AGENTS.md)
- 隔離state、専用ポート、private HOMEと実PTYを使い、稼働サービス・一般利用中のCLI・実資格情報にアクセスしない。完了に実Codexの挙動が必要なときは固定CLIを隔離HOME・loopback試験モデル・`--no-daemon` で起動する既存フィクスチャを使う。Vueは実ブラウザーの描画か、そのブラウザー自身のWSを観測する。 [既存の完了投影](../../../scripts/smoke_ssh_notification_projection.py) [ブラウザー観測規約](../../conventions/e2e-observe-browser.md)
- 保存済み旧通常バイナリに同じ新規横断シナリオを与え、新しいアサートが実際に失敗する出力を残す。同じ保存済み修正バイナリペアと同じフィクスチャで正例を再実行し、識別情報と結果を記録する。実装修正に固有の負対照が必要なら対象の変更だけを戻して確認し、差分を復元した後も同じ修正済みバイナリを用いる。 [回帰負対照の規約](../../conventions/regression-negative-control.md)
- T3はtestの前に実バイナリで結合結果を確認し、正式な `aidev smoke` はコミット済み候補を作業フォルダ外のworktreeで起動する。T1・T2の独立 `taskcheck`、work単位の `cross` と別コンテキストの最終レビュー、修正差分の再点検、strict検査を通す。正式受入は検証したLinuxローカル通常TUIの範囲で判定し、他OS、遠隔機器の完了、性能の未測定範囲は該当の台帳を進めない。 [移行台帳](../../../docs/migration/progress.json)

## タスク

- [x] T1: 現行通知の有界な横断購読を管理WSへ追加し、所有と公開境界を検証する
      対象: `crates/protocol/src/notifications/live.rs::{Selection,Snapshot,LiveNotice}` に隣接する横断型、`crates/server/src/runtime/ws.rs::Method` と `ws/notifications/live.rs::Live::{subscribe,receive,deliver}`、`runtime/panes/{hub.rs::live_notice_lookup,notifications.rs::{NoticeChanges,WorkspaceChanges,ObservedLiveNotices}}`、`runtime/ws/publication.rs::queue_live_notices`、`runtime/lifecycle.rs::ConnectionGrant::is_normal_for`、`runtime/panes/tests/notification_ws.rs`、参照 `crates/domain/src/validate.rs::snapshot` / 根拠: research A1、A2
      依存: なし
      AC: AC1, AC3, AC4, AC5, AC-I1
  - 新規横断の開始・解除・更新を追加し、通常管理WSの認証、1接続1購読、全64件、65件・不正形式の拒否、閉じた後の回収と零購読時の負荷を確認する。現workspaceの既存購読は同じ接続で独立して維持する。
  - 現行の通知証跡と送信直前の保護を再利用する。旧候補の遅延と置換、通知・run・構成・認証失効、アタッチ・ブリッジの拒否、完了投影の範囲をプロトコル試験とサーバーの結合試験で確かめる。プロトコル・所有・失効を扱うため独立 `taskcheck` を掛ける。

- [ ] T2: 通常TUIの一覧、共有判断、横断移動と端末復帰を結線する
      対象: `crates/tui/src/connection/tab.rs::{enable_waiting,inherit_waiting,visible_waiting_rows,Endpoint::open_tab}` と `TabRequest::Waiting`、`connection/tab/waiting.rs::labels`、`connection/tab/waiting/decisions.rs::Decisions`、`connection/machine.rs::Endpoint::supports_machine_selection`、`view/tab.rs::{show_waiting,open_waiting}` と `focus_waiting_notice`、`view/tab/waiting.rs::WaitingView`、`input.rs::route_key` / 根拠: research A3、A4、A5
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 開閉時の購読、同期表示、全ワークスペースの構成によるラベル、時刻順、狭幅の操作ガードとキーを結線する。再並び・消失・同名・途中リサイズ、旧世代の応答、時刻不明、制御文字を狙った単体試験で確かめる。
  - `Decisions` に先送りと対応済みを委ねる。通知・所属・runを照合して対象に戻る操作は描画・ACKまで扱い、取消・失効・応答不明と通常入力の隔離を確認する。判断保存・接続所有・通常入力境界を扱うため独立 `taskcheck` を掛ける。

- [ ] T3: 実TTY・配布Vue・実SSHの結合試験、正式起動入口、利用手順を整える
      対象: `scripts/smoke_terminal_waiting_list.py`、`scripts/smoke_terminal_waiting_decisions.py`、`scripts/smoke_ssh_notification_projection.py` の実PTY・管理WSのフィクスチャ、`web/tests/notifications.spec.ts`、`scripts/smoke`、`.aidev/config.yml::smokeCommands`、`docs/tui.md` / 根拠: research A3〜A5、「影響範囲」、design「受け入れ基準との対応」
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 複数ワークスペース・タブの実TTYで、先送りの再発見、Vueとの相互反映、同じrun・PIDへの復帰、切断・再起動・認証失効、古い選択、入力隔離を検証する。Vueの既存通知と登録SSH先の待機・完了の公開範囲を確認する。旧通常ペアの新規アサート失敗と同じ固定正例ペアの再確認を記録する。
  - 通常入口と利用手順、外部worktreeの正式スモーク入口、固定候補・観測点・証跡をtest工程へ引き継ぐ。このタスクの差分は試験・試験入口・手順を対象とし、個別の `taskcheck` は掛けず `cross` と独立最終レビューで点検する。
