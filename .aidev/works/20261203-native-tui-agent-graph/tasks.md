# タスク：通常TUIの連携グラフ

## 実装方針

通常TUIからローカルグラフを開き、対象のライブ端末を操作し、共有の連携とペインを設定して通常画面へ戻る経路を一つのworkで受け入れる。現在観測と表示、ライブ窓、共有変更、結合検証の四タスクを同じworkに置く。利用者の経路を単独では満たせない部品ごとのsubtask分割は行わない。固定TypeScriptの範囲は主担当の一次照合を使い、Rust側は現行API・保存・VT・起動所有を再利用する。 [要件](requirements.md) [設計](design.md) [構造設計](architecture.md) [主担当の一次照合](primary-notes.md)

## 作業順序と依存関係

下の `依存:` に従う。Viewer・入力・管理WSを順に変更するため、共有ファイルへの並行編集を避ける。主担当が一次資料と依存箇所の照合、ソースの固定、整形・実行検証、工程記録・チェック・Gitを担当する。実装担当は割り当てた差分と試験の準備を終えて主担当の実行前に停止し、アンカー外へ調査や変更が必要になった場合は場所と理由を渡す。主担当が該当の未計画探索を記録する。各タスクは検証と必要な点検後にローカルコミットを作り、作業ブランチへpushする。 [PJの進め方](../../../AGENTS.md)

## リスク / 留意点

- 利用枠の回数は、設定改訂が同じまま予約・払戻しで変わる。保存済みの正本を小さい観測で読み、既存Vue・CLIの電文に変更を混ぜない。グラフ中の親WSは通常投影を止め、元タブ消失と機器の接続失効を区別する。上限と極端な座標での描画量・鮮度を確認する。 [調査 A1・A2](research.md#実装検証アンカー) [取得と鮮度](design.md#インターフェース--取得と鮮度)
- ライブ窓の物理WS、対象のrun、表示範囲、描画済み世代を照合し、同じ外側TTYの通常画面と入力を共有しない。実PTYの寸法と別クライアントの正当な入力を保つ。 [構造設計の窓](architecture.md#グラフ窓通常画面)
- 追加を受付済みのサーバージョブは、その試行の作成・起動・任意の監督線を所有する。期限切れ・資格失効と、すでに受理された保存や子の結果待ちを分ける。結果を証明できなければ再送せず、確認できた位置だけを保持する。T4で製品の修正が要ると分かった場合は、対応するT1〜T3へ戻して検証・独立点検をやり直す。 [段階結果の契約](architecture.md#ペイン追加と段階結果)

## テスト方針

- 主担当が変更対象を固定してから `cargo fmt -- --check` と関連する `cargo test --release --locked` を既存release targetで実行する。`cargo fmt --all`、デバッグビルド、全量targetの増設、全体スイートの重複を避ける。T1〜T3の検証は変更した型・ライブラリ・WS・TUIの範囲で進め、製品候補が揃ったら通常 `soda` と `sodactl` のペアを一度ビルドする。T4はその固定ペアを使い、製品差分を直した場合だけ影響範囲を検証して候補を固定し直す。件数は重複を除いて記録する。 [PJの検証条件](../../../AGENTS.md)
- 個々の上限、状態表の組合せ、遅延や競合の各境界はRustの単体・結合試験で絞って確認する。利用者の一連の操作、表示・キー・マウス・実際の入力先は通常バイナリの実TTYで観測し、単体試験だけで受入にしない。HOME、state、資格、ポート、必要な名前空間を隔離し、実アカウント・外部AIサービス・稼働サービスを使わない。隔離engineからcwd・run・起動を観測できる印を出す。Vueは配布画面のDOMまたはそのブラウザー自身のWSを確認する。 [ブラウザーの観測規約](../../conventions/e2e-observe-browser.md) [既存の起動試験](../../../crates/server/src/runtime/http/work/operator/tests/launch.rs)
- 起動や画面復帰ではヘッダーやカーソルを入力再開の代わりにせず、現在の対象PTYが受けた新しいraw入力または隔離ファイルの印を確認してから次のキーを送る。画面の全案内は開く前のオフセットから待つ。複数の外側PTYは未操作側を含めて各FDを一つのreaderで排出し、例外を試験へ伝える。入力の隔離はその時点の実際の宛先のバイトから判断する。 [既存の実TTY入力試験](../../../scripts/smoke_terminal_tab_input.py) [実TTYの観測方針](design.md#異常系と検証方針)
- 旧通常ペアは `.git/aidev-notification-fixtures/tui-agent-graph-primary/baseline-normal-reference-v1.json` の記録とSHA・modeを照合する。隔離した同じ条件で旧ペアを使い、新しいグラフの識別アサートが実際に落ちた生出力を保存する。同じ固定済みの修正ペアを再実行して正例に戻ることを確認する。T4のコミット済み候補には通常入口を用いる正式 `aidev smoke` を外部worktreeで掛ける。 [負対照の規約](../../conventions/regression-negative-control.md)
- T1〜T3はプロトコル・所有・保存・権限・入力の境界を含むためタスクごとに独立 `taskcheck` を行う。T4の試験・手順差分は `cross` に含める。結合後の `cross`、別コンテキストの独立最終レビュー、指摘を直した差分の再点検、strictに通してから、履歴を保った `--no-ff` でmainへ統合してpushする。PRを作らず次の利用単位へ進む。台帳の判定は `T8.18.graph-tui` の Linuxローカル通常入口に限る。遠隔グラフ・他OS・未測定性能を同時に加算しない。 [受入の境界](primary-notes.md#受入の境界) [移行台帳](../../../docs/migration/progress.json)

## タスク

- [x] T1: 現行のグラフと使用枠を取得し、通常TUIのグラフ画面を結線する
      対象: `crates/protocol/src/graph.rs`（追加、`lib.rs`から公開）、`crates/domain/src/graph_links.rs::{serialize_public_links,reserve_delivery,release_unwritten}`、`crates/server/src/runtime/{ws.rs::Method,ws/graph.rs::{start,respond_projection,deliver},ws/graph/runs.rs::Screen,panes/graph.rs,panes/hub.rs::{graph_observation,publish_graph_revision},panes/mod.rs}`。TUIの `crates/tui/src/{input.rs::Overlay,interactive.rs::LocalAction,connection/tab.rs::TabConnection,view/tab.rs::Viewer,view/tab/graph.rs}`（`graph.rs` 追加）。既存wireの照合先 `crates/sodactl/src/graph_reads/wire.rs::Projection`、`web/src/graph-links.ts::graphLinks` / 根拠: research A1、A2、A3、architecture「グラフ、窓、通常画面」
      依存: なし
      AC: AC1, AC2, AC6, AC7, AC-I1, AC-I3, AC-I5
  - `graph_screen_read` の閉じた形・通常grant・64/512/512・256KiBと、設定改訂を変えない利用枠観測を結線する。公開境界、使用数の増減、旧閉形の回帰、過剰・不正入力を関連の型試験とWS結合で押さえる。
  - 親WSで機器全体の構成と設定watchを所有し、開画面中だけ有界に取得する。画面を閉じた後の旧結果、元タブが閉じても残るグラフ、読直し・期限、タグと選択、ノード／背景のドラッグ、古い座標、狭幅と極値クリッピングを確認する。描画・所有・プロトコルの独立 `taskcheck` を掛ける。

- [x] T2: 一つのライブ端末窓を開き、同じ実行とグラフ・通常画面の間を戻れるようにする
      対象: `crates/tui/src/view/tab/graph/window.rs`（追加）、`view/tab/graph.rs`、`view/tab.rs::{pause_for_overlay,resume_paused_tab,handle_mouse,draw_graphics_frame}`、`connection.rs::Endpoint::connect_in_tab`、`connection/tab.rs::{confirm,ack,open_tab}`、`{projection,screen,interactive,input}.rs`、`input/extended.rs::ExtendedKey`。参照 `crates/server/src/runtime/ws.rs::Method::{PaneSubscribe,PaneConfirm,PaneUnsubscribe}` / 根拠: research A3・F8〜F11、architecture「グラフ、窓、通常画面」
      依存: T1
      AC: AC3, AC6, AC7, AC-I1, AC-I3, AC-I4, AC-I5
  - 子WSの単一所有を既存投影・VTに結線する。表示先頭とマウス変換、画像とclipboardの所有、確認・実描画・ACK、窓の解除と有効な通常画面への復帰を共用する。対象の終了・移動や別クライアントで実PTYを引き継いだ際の誤入力を防ぐ。
  - 修飾入力を折り畳む前の識別とlegacyの代替キー、複合read・マウス描画世代・分割貼り付け・遅延clipboardを有界なTUI試験で確認する。実TTYでの同PIDと実際の受け手はT4で観測する。接続と入力所有の独立 `taskcheck` を掛ける。

- [x] T3: 連携線の設定と既存タブへのペイン追加を操作できるようにする
      対象: `crates/protocol/src/graph.rs`、`crates/domain/src/{graph_links.rs::Patch,operations.rs::Edit}`、`crates/server/src/runtime/{ws/graph.rs,panes/hub.rs::{terminal_tab_digest,persist_graph_settings},panes/operator_jobs.rs::{reserve_operator_pane,install_operator_pane},operator_requests.rs::{Broker,OperatorLaunch},operator_requests/{graph.rs,records.rs},caller.rs::CallerGrant}`（`operator_requests/graph.rs` 追加）、参照 `crates/tasks/src/file.rs::InitialLaunch::interactive`。TUIの `crates/tui/src/{connection/tab.rs,view/tab/graph.rs,input.rs,interactive.rs}` のフォームと受付結果 / 根拠: research A1、A4、architecture「ペイン追加と段階結果」、設計の期限・失効表
      依存: T2
      AC: AC4, AC5, AC6, AC7, AC-I2, AC-I3, AC-I5
  - 現行パッチによる線の追加・編集・削除と停止・再開をフォームへつなぐ。既存タブを指定する `options/add/receipt/continue`、通常セッション、`target_stamp`、`boot_id`・操作ID・試行番号の所属を揃え、起動と任意の監督線までサーバージョブが保持する。
  - 受入容量・nonce期限、重複操作、期限と資格失効の全段階、未受付取消、受理済み保存・子回収、確実な未適用だけの継続、不明結果での再送なしを小さい状態試験とHub/WS結合で検証する。実engineの既存タブへの結果と通常入口はT4で照合する。保存、所有と権限の独立 `taskcheck` を掛ける。

- [x] T4: 通常TUIで一連の操作を検証し、回帰試験・正式起動入口・利用手順を揃える
      対象: `scripts/smoke_terminal_agent_graph.py`（追加）、`scripts/{smoke_terminal_tab_input,smoke_terminal_notification_inbox,smoke_terminal_notification_inbox_transport,smoke_terminal_agent_fork,smoke_terminal_inline_images,smoke_graph_revision_watch,smoke_agent_graph_links,smoke_cli_graph_reads}.py` の再利用フィクスチャ、`web/tests/{graph-local,graph-links,graph-revision}.spec.ts`、`scripts/smoke`、`.aidev/config.yml::smokeCommands`、`docs/tui.md` / 根拠: research A5、architecture「tasks への申し送り」、design「受け入れ基準との対応」
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 通常の二つの起動方法で、セル上の関係と使用枠の確認、ノードと背景のドラッグ、元タブがなくなったときの表示、1窓と同じPIDでの入力・マウス・貼り付け・クリック・キー代替、線とペインの変更、通常画面への復帰を一連の実操作として観測する。物理接続・認証失効と部分成功を隔離フィクスチャで再現し、状態表の網羅はT3の結果を引き継ぐ。
  - 配布Vue自身の描画・WS、CLIと既存SSHの機器境界を確認する。旧通常ペアのグラフ識別失敗と同一修正ペアでの再実行、正式外部worktreeスモーク入口を用意し、通常の使い方と制限を文書化する。製品コードは各担当タスクで扱い、ここは試験・入口・利用手順の差分を `cross` と独立最終レビューで点検する。

## 実装中の追加照合

T3確定後、rootが同列ノードのport/最終描画を追加確認したためT1を再開する。上下portの局所修正と最終cell試験を通常pair build前に行う。task/workは増やさず、規定2回済みのtaskcheckをR3へ延長せずD10の通りcross/独立最終reviewへ明示する。T4の実TTY受入は引き続き必須。
