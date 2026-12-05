# タスク — Webで同じタブの端末配置を整理する

## 実装方針

通常 Linux Web の配置フォームから入替え・辺移動・置換を利用できるよう、既存 Arrange の HTTP 公開、Vue の操作、実ブラウザの受け入れを 1 work にまとめる。画面取得・所有・PTY・保存は既存経路を使う。 [仕様](design.md) [実装アンカー](research.md)

## 作業順序と依存関係

下の `依存:` に従う。実行・工程記録・チェック更新・Git は主担当が行う。T1 は権限、T2 は操作・画面・入力の所有を独立 `taskcheck` に掛ける。T3 の fixture・入口・手順は `cross` で接続を点検する。最終差分と証拠に fresh final、修正差分に独立再レビューを掛ける。

## リスク / 留意点

- 置換は見えていなかった peer を終了対象にできる。Prepare/Apply は同じ接続で全 slot の witness を再照合し、Verify は現接続で旧 After を照合する。zoom 解除で存続する別の端末が新たに可視になる。
- `PaneLayout` の再配置で、同じ UUID/run の pane でもビューの DOM が交換される可能性がある。source の入力復帰と、再配置後に可視となる存続 pane の出力をそれぞれ確認する。

## テスト方針

- 変更した Rust 契約と Web の単体試験を一度実行する。共有経路に変更がある場合は関係する既存の client / transfer 試験を含める。比率調整、未変更の TUI・保存・他 OS の確認は、共有変更や実際の退行の疑いに応じて範囲を決める。
- 結合はコミット済みの repo 外 worktree で、固定 release `soda` とその埋め込み Vue の正式 smoke に集約する。途中は単体と高リスク箇所の限定確認に絞り、成功済みの結合ケースを繰り返さない。実 UID、repo 外の私有 HOME/tmp/XDG、既存 release target を使う。配置・出力・focus・送信はブラウザで判定し、state/status は所属・実行・保存を裏付ける。新機能の異常系は直接試験し、修正前の失敗は実際の不具合を修正する回帰で確認する。 [E2E 規約](../../conventions/e2e-observe-browser.md) [回帰修正の規約](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: Linux の通常 HTTP に既存 Arrange を公開し、normal grant の境界を検証する
      対象: `crates/server/src/runtime/http.rs::router, local_terminal_router, admit, receive_body`、`crates/server/src/runtime/http/pane_arrangement.rs::manage`、`crates/server/src/runtime/panes/pane_arrangement.rs::arrangement_inner`、`crates/server/src/runtime/lifecycle.rs::ConnectionGrant::is_normal_for`、`crates/server/src/runtime/bridge/local_tui/tests/pane_arrangement.rs::private_arrangement_plan_binds_grant_and_preserves_runs`。参照 `http/pane_transfer.rs::web_pane_transfer_screen_begin_and_guards` と `bridge/service_tests.rs::web_pane_transfer_rejects_bridge_fixed_grant`。根拠 `research.md`「HTTP と権限」「grant の区別」
      依存: なし
      AC: AC1, AC2, AC4, AC5
  - 現行 path と handler を公開ルーターに追加し、handler と pane owner で明示 normal grant を検査する。既存 origin、通常 cookie と同一接続、body 上限、厳密な要求・応答・拒否型を使う。既存のローカル TUI 入口はそのまま通ることを確認する。
  - 既存試験末尾の通常 Web `NOT_FOUND` を、通常ログインの live lease と直前の `stopped_applied.result.after.screen` での Begun 成功・参照のみの検証に更新する。認証なし、別セッション、失効、固定 bridge grant、入力制限を対象にした focused 契約試験を追加する。既存の長い試験と focused 試験が `arrangement_plan` でまとめて選択できる名前にし、`cargo test --release --locked -p sodashitsu-server --lib arrangement_plan` で同じ release 試験バイナリを一度実行する。

- [ ] T2: Vue の配置フォームを現行 API と描画・入力に結線する
      対象: `web/src/client.ts::http, transferConnection, transferHttp, view, reconcile, refreshGraphPaneStatus, currentPaneStatus` と `entry.model.current` からの描画、`web/src/pane-transfer.ts::capture, screen, equal`、`web/src/pane-transfer-operation.ts::PaneTransferOperation`、`web/src/components/WorkspaceSession.vue::transferProjection, registerView, render, transferFinish, inputBlocked, otherDialogOpen` と端末ツールバー、`PaneLayout.vue` の pane slot、`PaneView.vue::apply, focusHeading`、`PaneTransferDialog.vue` の focus、配置用 decoder・dialog・unit（新規）。根拠 `research.md`「Web の画面と送信」「Web の操作記録と入力復帰」「Web ダイアログの比較」
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 既存の canonical screen read、画面投影と構造比較を使う。strict な外枠・4 拒否コード・nullable・UUID/digest を検証し、同タブのレイアウト葉順の source/peer と Begin/Prepare/Apply/Verify を対応付ける。`classify` に沿って Swap/Edge の可視 run 一致と、置換時の peer 除外・存続 run 保持・zoom 解除による可視 run の追加を判定する。
  - 操作・相手・辺の選択、停止の影響確認、独立した確定を modal に置く。送出前の同期予約、送出後の一件保持、現接続での旧 After の Verify、失効での破棄を既存機構に合わせる。画面・接続・選択要求・操作・focus 所有を判定し、閉じた画面や別選択へ遅い応答が介入しないようにする。初期と確認の focus、キーボード・IME、背景入力の抑止を結線する。
  - 描画の復帰は既存 `client.view` の可視購読・run snapshot、`WorkspaceSession` の現ビューと `PaneView.apply` の所有に沿う。配置後は After と現行 layout/zoom、source の status/run と描画を確かめ、同じ source の入力欄か停止見出しへ戻す。DOM が交換される存続 pane も、正しい run の描画を維持できることを検証する。
  - 配置 DTO の要求との不一致、peer の順序と重複、置換後の可視 run、同期予約、結果不明と接続変更、共有 helper を変更した範囲を関連 unit で確認する。Web を型検査して `web/dist` をビルドし、配信する追跡済み成果物を同じタスクに含める。

- [ ] T3: 既存 fixture でブラウザの利用操作を検証する入口と利用手順を追加する
      対象: `web/tests/web-pane-arrangement.spec.ts`（新規）、`web/tests/web-pane-transfer.spec.ts`（既存例）、`web/tests/work-inspection-harness.ts::test`、`web/tests/harness.ts::frames, login, create, input, output, state, status, tabTo`、`web/playwright.config.ts::testMatch`、`scripts/smoke`、`.aidev/config.yml::smokeCommands`、`docs/web.md`「タブとペインの整理」。根拠 `design.md`「ドメイン固有の考慮と検証」
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - ①キーボードで開く・選択・確認・取消から Swap/Edge を確定する。DOM の位置関係と、操作前に出した source/peer の固有出力が選び直さずに各 pane で見えることを確認し、同じ source run の入出力、IME と背景入力の遮断も確認する。②停止 source を拡大した状態から隠れた稼働 peer を置換する。終了対象と取消の影響を確認し、確定後に相手だけが終了したこと、第三の存続端末が zoom 解除で固有出力ごと可視となり、停止 source の見出しに戻ることを確認する。既存の通常保存から再起動後の配置を確認する。③Apply の実応答を喪失させ、閉じて物理再接続した同 login で一度だけ Verify する。Apply が一回であること、遅い応答が別選択・閉じた画面・別 login に反映されないことを確認する。
  - 既存の固定バイナリ方式で正式 smoke に登録し、利用手順に配置操作、終了確認、結果照合を追記する。T3 内では入口・fixture の準備を確認し、全ブラウザケースは正式別 worktree の smoke に載せる。
