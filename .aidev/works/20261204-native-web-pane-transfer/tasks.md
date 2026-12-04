# タスク — Webから端末ペインを別タブへ移す

## 実装方針

通常Linux Webの元画面照合から既存／新規タブへの移動、結果の再照合と端末復帰までを1つのworkで扱う。既存のpane owner、移動・保存・TUI wireを利用する。[要件](requirements.md) [仕様](design.md) [実装アンカー](research.md)

## 作業順序と依存関係

下の `依存:` に従う。主担当が検証の実行、aidevの記録、チェック更新、Gitを行う。T1・T2は所有と状態の境界を各 `taskcheck` に掛ける。T3はfixture・入口・手順を `cross` と独立最終レビューで点検する。

## リスクと留意点

- 通常cookieに対応する有効なnormal WS接続を要求する。画面比較はlayout・zoom・元の所属・可視run・input・保存済みfocusに及び、観測した元画面からのみBeginへ進む。
- 送信済みの記録とユーザーの画面選択は別の寿命を持つ。未確定な通信結果を成功や取消に置き換えず、遅い応答では閉じたフォームや他の選択へ介入しない。

## テスト方針

- 主担当が既存release targetで変更範囲のサーバー契約試験を一度実行する。Vueは該当するclient/unitと型検査を行う。共有経路の変更や実際の退行が疑われる場合は影響する既存試験を追加する。未変更のTUI・domain・protocol・他OSの全面再試験は行わない。
- 正式結合ケースは、コミット済み別worktreeの `./scripts/aidev smoke` で固定release成果物に対して一度実施する。途中は対象unit・高リスク部分の限定確認に絞る。ブラウザーのDOM・フォーカス・送受信を観測し、状態APIは実際の所属・run・保存の照合に使う。新機能は異常系を直接試験し、実際の不具合修正で回帰試験を足す場合に修正前の失敗を確認する。[E2E規約](../../conventions/e2e-observe-browser.md) [回帰修正の規約](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 通常Linux HTTPに元画面の読取りと既存の移動入口をつなぐ
      対象: `crates/server/src/runtime/http.rs::router,local_terminal_router,admit,receive_body`、`runtime/http/pane_transfer.rs::manage`、`runtime/panes/mod.rs::Operation`、`runtime/panes/hub.rs::State`、`runtime/panes/pane_transfer.rs::transfer_inner`。再利用 `runtime/panes/pane_arrangement.rs::screen`、`runtime/panes/pane_management.rs::observe_terminal_slots`、`runtime/lifecycle.rs::Clients::connection,ConnectionGrant` / 根拠: research Q1–Q2
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
  - ID3件のreadから同じpane ownerでcanonical screen・layout・zoom・端末ID集合を返し、通常ルーターに既存move handlerを登録する。valid origin、正常なcookieとconnection、JSONとサイズ境界を既存HTTPの通り検査する。移動の既存型・処理とTUI入口を維持する。
  - 通常ルーターからのscreen/Beginの成功と読取りで配置が変わらないこと、別session・失効した接続・bridge/fixed grantの拒否、strict shapeとbody境界を確認する。追加サーバー試験は `cargo test --release --locked -p sodashitsu-server web_pane_transfer` でまとめて選べる名称にする。所有・ルートはtaskcheck対象。

- [x] T2: Vueで移動先選択、確認、結果照合、端末への復帰を実装する
      対象: `web/src/client.ts::Client.http,localManagementConnection,refreshState,view,refreshGraphPaneStatus,discardInput`、`web/src/protocol.ts::document,layout` の既存検証、`web/src/components/WorkspaceSession.vue::choose,selectGraphPane,registerView,inputBlocked,otherDialogOpen` と端末toolbar。移動wire検証と専用modal、`web/tests/client.test.ts` の既存transport fixture / 根拠: research Q1–Q3・「既存UIとの比較」
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 元の描画から捕捉した画面とread返信を比較し、strictなHTTP/wire/context検証を経てBegin・Prepare・Apply・Verifyをつなぐ。native modalで候補・不可理由・閉鎖影響・結果を提示する。確定はawait前にロックし、modalを閉じても送出済みplanを1件保持する。
  - 切断・不明後は同じplanのAfter照合とstate再読を許し、認証リセットで記録を消す。現在選択のworkspace/tab/pane/runと描画が一致した場合に入力・focusを復帰させる。候補/planへの遅い応答、接続変更、背景入力、IMEキーを仕様に沿って扱う。
  - replyのshape/status・所属不整合、元画面の照合、重複確定、既知拒否と結果不明、旧epochを使った確定の拒否と現epochのVerifyを関連するclient/UI unitで確認する。状態・送信・入力はtaskcheck対象。

- [x] T3: 実ブラウザーの利用経路、正式スモーク入口、利用手順を揃える
      対象: `web/tests/web-pane-transfer.spec.ts`（新規）、`web/tests/work-inspection-harness.ts::test`、`web/tests/harness.ts::frames,login,create,input,output,state,status`、`web/tests/graph-pane-create.spec.ts`（既存例）、`scripts/smoke` と `.aidev/config.yml::smokeCommands` の登録、`docs/web.md`「タブとペインの整理」 / 根拠: design「振る舞いの詳細」「受け入れ基準との対応」
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 既存の隔離server/browser fixtureで、①キーボードで選択・取消・確定して既存タブへ移し、同UUID/runの出力・入力と背景入力の遮断を確認、②新規タブと元閉鎖の確認から通常再起動後の配置を確認、③Apply応答喪失から同一ログインで再接続して結果照合し、Apply一回と遅い結果の画面・認証境界を確認する。IMEはブラウザーのcompositionイベント境界を観測する。既存のグラフ選択は変更の影響を押さえる確認に絞る。
  - ブラウザーは配布候補の埋め込みVueを使い、HTTP要求とPTYフレーム、ユーザーから見える結果を記録する。必要なfixtureと手順、正式の呼び出しを追加する。taskcheckは省略し、結線をcross、受け入れ証拠を独立最終レビューに渡す。
