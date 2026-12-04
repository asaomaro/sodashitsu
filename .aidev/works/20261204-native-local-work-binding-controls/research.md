# 会話の作業先とメモを通常CLI・TUIから扱うための調査

調査時点のRust製品は `bb43022a5f21b6bf5b954a5286b7a40722f0414e`、参照した固定TypeScript版は `176b20258b2082fa92b70abebc07e08e3023caef`。一次資料は主担当が直接照合した。[対象と版](primary-notes.md#L3) [要件](requirements.md)

## 調査の問い

- **Q1** 通常認証、元会話、対象PJ、保存済みの固定版をそれぞれどこで照合するか。確認後から要求受付までの交代と、通常再起動後の再開をどの状態で判定できるか。
- **Q2** メモの版と本文をどう検証できるか。送出済みの変更で応答が途切れた場合、どこまで結果を観測できるか。
- **Q3** 通常CLIと担当ペイン用CLIはどこで分かれるか。通常TUIで既に使われている選択・確認・取消・編集・端末復帰の規範は何か。
- **Q4** 既存のHTTPスモークはどこまで検証しており、通常CLI・TUIの受入検証にどの設備を使えるか。

## 判明した事実

### 通常認証と会話の固定（Q1）

- **F1** Linuxの通常認証はセッションCookie付き `POST /api/v1/work/binding` を使う。元のworkspace・pane・runは完全UUID。読取り、設定、解除は厳密なJSONで、要求・応答は1 KiBまで。初回設定の期待固定版は明示的な `null`、変更と解除は保存済みの版を照合する。状態は `unbound`、`awaiting_report`、`ended`、`stale`、`bound` で、対象workspaceは `bound` の応答に入る。クライアント用の完全な応答パーサーは未実装。ブリッジのHTTP入口は404になる。[P1–P2](primary-notes.md#L7)
- **F2** 受付時に通常認証と実行中の元ペインを確認し、Hubから現在の会話報告とrunの証明を取得する。設定時に対象workspaceの設定世代・パス・ディレクトリ実体も取得し、確定前と返信前まで照合する。解除は現在のrunと固定版を要し、会話交代後の古い固定も明示的に解除できる。認証セッションと物理接続には別の有効期間がある。[P3–P4](primary-notes.md#L9) [P6–P7](primary-notes.md#L12)
- **F3** 上の証明は要求到着後に取得する。現行ワイヤには確認時の会話報告の版や対象PJの世代・実体の期待値がない。同じrunでの会話交代や対象workspaceのPJ変更が受付前に起きると、同じ保存済み固定版で新しい対象に固定し得る。直前の読取りを挟んでも、その応答から変更要求の受付までの遅延は残る。[P1](primary-notes.md#L7) [P3–P6](primary-notes.md#L9)
- **F4** 永続文書はペインごとに固定版・エンジン・会話・対象workspace・PJの識別情報を保存する。通常再起動後は新しい実行の会話報告と対象ディレクトリの実体を再確認し、合致した固定を使う。保存済みの値だけで操作権限は成立しない。固定TSも保存した元会話・種類と対象フォルダ・ルート・実体を照合してから固定先を使う。[P4](primary-notes.md#L10) [P8](primary-notes.md#L14) [P18](primary-notes.md#L30)

### メモの版と結果の照会（Q2）

- **F5** `POST /api/v1/work/memory` の一覧・読取り・書込みは元のworkspace・pane・runと現行の固定版を要求する。名前は先頭ASCII英数字で最大128バイト、末尾のドットとOS予約名を拒否する。本文はUTF-8で最大256 KiB、元ペインあたり200件、HTTPの要求・応答は2 MiBまで。領域は私用の所有者とモードを要求し、リンクや特殊ファイルを拒否する。作成は本文の期待版を `null`、更新は読んだ内容のSHA-256を渡し、同一内容の更新は版を維持する。[P2](primary-notes.md#L8) [P9–P10](primary-notes.md#L15)
- **F6** メモの `Reply::parse_fields` はアクション別のフィールド、名前、一覧順・重複、型と容量を検査する。外側のversion・binding_revision・actionの照合は呼出側に残り、読取本文と内容版のハッシュ照合には既存の `Version` を使える。[P9–P10](primary-notes.md#L15)
- **F7** 固定・メモは同時4件、期限5秒で、受付済みの書込みは共通writerとサーバー所有のジョブで処理する。確定中の期限切れなどは `503 work_binding_outcome_unknown` になり得る。認証失効は効果が生じた後も認証エラーになり得るため、送出後の401から未実行を確定できない。メモに独立した変更履歴や結果照会APIはない。固定と同名メモを読み直すと現在の内容と版が分かるが、その一致から送信者や保存の因果は特定できない。[P2–P3](primary-notes.md#L8) [P10](primary-notes.md#L16)

### 利用入口と相互作用（Q3）

- **F8** Rustの `workspace` は通常管理の先行分岐、既存の `work` は専用のhandoff・exec・mcpまたは担当ペイン用project_readへ進む。担当ペインのMCPは `observe_memory` 経由でメモを扱える。Rustの `Query::parse` は `memory` を受け付けず、`sodactl work memory` と通常認証の固定・メモコマンドは未実装。通常CLIにはTLS/CA、Origin、セッションCookieと、送出段階や既知IDを含めて出力先・終了コードを分ける実装がある。固定TSのCLIは引数とinspectで対象を絞り、bind/status/unbindとmemory list/read/writeを使い分ける。bind後の案内は対象を示し、組込みツールやMCPの行き先を自動変更しない。[P11](primary-notes.md#L20) [P13](primary-notes.md#L22) [P17](primary-notes.md#L29)

| 既存の操作 | 開く・選ぶ | 確定・取消とキーボード | フォーカスまたは対象 |
| --- | --- | --- | --- |
| Rust通常TUIのPJ・ファイル | 専用画面から一覧と編集へ進む | Escで階層を戻る。未保存の確認は編集継続が初期選択。Enterで改行し、Ctrl+Rは記録の確認に使う | 応答を画面の世代に照合し、復帰ではrunと描画ACKを確認する。[P12–P13](primary-notes.md#L21) |
| Rust通常TUIの予約 | 有限一覧から対象を選んで下書きへ進む | 確認、下書き、処理結果を別の状態で扱う | 既存の通常画面復帰を使う。[P13](primary-notes.md#L22) |
| 固定TSのCLI | 対象を引数とinspectで指定する | コマンドと引数で固定・解除・版付き更新の意図を示す | 引数とinspectで選択した固定先を後続操作で再照合し、PJ交代時は中止する。[P13](primary-notes.md#L22) [P17](primary-notes.md#L29) |

- **F9** 通常TUIのファイルエディターは原文のUTF-8、CRLFを一単位とするカーソル、TAB幅、Unicodeの表示幅、本文ごとの改行形式を扱う。描画側は安全化した表示幅で切り詰めとカーソル表示を行う。ファイル編集の上限は512 KiBで、メモの256 KiBとは異なる。キー経路の現況も一次資料に記録済み。[P9](primary-notes.md#L15) [P14](primary-notes.md#L23)

### 検証設備（Q4）

- **F10** 既存のHTTP・保存・ペインの試験は、権限、scope、実rename、結果不明を扱う。既存スモークは実PTYとreport-hook、HTTPによる固定・メモ・再起動・PJ差替えを検証する。新しい利用入口のためには、前workの通常両起動・内外PTY・HTTP遅延・入力隔離を扱う設備が使える。前workには固定配布pairをcommitted別worktreeで起動した記録がある。[P15–P16](primary-notes.md#L24)

## 影響範囲と実現性

変更候補は、受け付ける確認情報を照合する通常HTTPと既存の固定処理、通常CLIの認証入口と応答検査、通常TUIの選択・編集・復帰、利用手順と結合検証。固定済みのPJ・メモの保存と再検証は既存サービスにある。処理中の現行性と、確認から受付までの現行性を同じ保証として扱うとAC2を満たせない。元会話の報告版・対象PJの設定世代と実体・通常セッション・物理接続の有効性には既存の照合点がある。[P3–P8](primary-notes.md#L9) [P11–P12](primary-notes.md#L20) [要件](requirements.md)

## 実装アンカー

| ID | 確認する場所 | 役割 |
| --- | --- | --- |
| A1 | `crates/protocol/src/work_binding.rs` の `Scope`、`Action`、`Request::parse`、`Status::encode`。 `crates/protocol/src/work_memory.rs` の `Name`、`Text`、`ContentVersion`、`Reply::parse_fields` | 固定・メモの厳密なJSON、上限、応答の現行契約。[P1](primary-notes.md#L7) [P9](primary-notes.md#L15) |
| A2 | `crates/server/src/runtime/http/work.rs` の `routes`、`binding`、`binding_error`。同階層の `work/memory.rs` の `execute`、`limit` | 通常認証のHTTP入口、状態・エラー・本体上限。[P2](primary-notes.md#L8) |
| A3 | `crates/server/src/runtime/work_binding/mod.rs` の `Broker::submit`、`admit`、`run`。同モジュールの `transaction.rs` の `Project`、`Job::plan`、`live`、`perform` | 受付、対象PJの捕捉、保存済み固定版との照合、公開と返信の現行性。[P3–P5](primary-notes.md#L9) |
| A4 | `crates/server/src/runtime/panes/work_binding.rs` の `BindingScope::report_revision`、`check_live_report`、`publish_report_for_session`。 `runtime/caller.rs` の `CallerGrant::check_connection`、`owner` | 元会話・runと認証・物理接続の照合。 `work_binding/document.rs` の `Binding`、`Document` が永続文書を持つ。[P6–P8](primary-notes.md#L12) |
| A5 | `crates/server/src/runtime/work_binding/memory.rs` の `version`、`Access`、`operate`、`perform` | 本文の版確認、私用領域と原子的な公開。[P10](primary-notes.md#L16) |
| A6 | `crates/sodactl/src/main.rs` の `main`。 `project_read.rs` の `Query::parse`、`observe_memory`。 `machines.rs` の `Server::connect`、`request`。 `workspace.rs` の `Error` と `workspace/project.rs` | 通常管理と担当ペイン操作の分岐、HTTP認証、送出段階の報告、稼働中の管理接続を使う操作。[P11](primary-notes.md#L20) |
| A7 | `crates/tui/src/connection/local_workspace.rs`、`view/tab.rs` の `Signals`、`view/tab/local_workspace.rs` の操作処理と保持状態、同画面の `ui.rs`、`editor.rs` の `Editor`、`render.rs`。 `view/tab/schedule.rs` と `input.rs` の `route_key` | 有界なHTTP、読取りと送出済み変更、画面の世代、確認・入力・描画と復帰。[P12–P14](primary-notes.md#L21) |
| A8 | `crates/server/src/runtime/http/work/{binding_tests,memory_tests}.rs`、`work_binding/tests.rs`、`work_binding/memory/tests.rs`、`panes/tests/work_binding_scope.rs`。 `scripts/smoke_pane_invocation.py`、`scripts/smoke_terminal_local_workspace.py`、`scripts/smoke_terminal_workspace_management.py` の `setup`、`launch`、`one_outer_read`、`frame`、`normal`、`fence` | 既存回帰と通常経路の実PTY・遅延注入・入力境界の確認設備。[P15–P16](primary-notes.md#L24) |
| A9 | `crates/tui/src/connection/tab.rs::Endpoint::{read_selection_state,workspace_choices,read_tab_state}` と `crates/server/src/runtime/http/work.rs::{error_parts,known_bridge_error}` | 既存の通常workspace/PJ一覧取得と有限HTTP status/code。root追読のP19–P20を参照。[一次資料](primary-notes.md#追加アンカーroot追読) |

## 実装時の注意

- 固定版のCASは保存済みの一件を照合し、メモの本文版は変更する本文を照合する。表示時点の元会話と対象PJの確認には追加の照合が要る。特にPJ設定が一度変わって元の値に戻る場合も、表示値の一致だけでは同じ意図と判定できない。[P1](primary-notes.md#L7) [P4–P6](primary-notes.md#L10) [要件 AC2](requirements.md)
- 送出後はHTTPステータスや画面の終了から効果を推測しない。元の対象・版・メモ名を保持して、有効な同じ範囲で明示的に再照会する。現在値が分かっても自動再送や古い書込み権限の再利用にはつながらない。[P3](primary-notes.md#L9) [P10](primary-notes.md#L16) [要件 AC4](requirements.md)
- TUIは本文の保存と表示用の安全化を分け、編集操作でもメモの256 KiBを維持する。既存スモークのHTTP正例と通常CLI・TUIの新しい正例は検証経路が異なる。[P9](primary-notes.md#L15) [P14–P16](primary-notes.md#L23)

## design への申し送り

- 確認した元報告と対象PJを、元の通常認証・物理接続・固定版に結び付けて変更受付で照合する契約を決める。確認情報の形式、有効期間と無効化、未報告・終了・古い固定の解除時に照合する条件を詰める。生の会話IDやディレクトリハンドルの公開、保存文書への追加は既存機構からの必須事項ではない。[P4–P8](primary-notes.md#L10) [未決定事項1](primary-notes.md#L34)
- 通常CLIのコマンド階層、明示確認の入力、応答検査の共有範囲と、TUIのキー・画面遷移は未決定。通常CLIでは対象と意図を引数で明示する固定TSの形を比較材料とし、通常認証と既存の担当ペイン用MCPの権限境界を保つ。TUIの比較材料は現行のPJ・ファイルの取消・入力境界・復帰と、予約の選択・確認・結果の構造。[P11–P14](primary-notes.md#L20) [P17](primary-notes.md#L29)
- メモの書込み結果と再照会結果を表示する条件、送出済み処理と未保存入力の保持・退役、同一内容の再読取をどう示すかを決める。編集・描画を再利用する際の256 KiB境界と、画面終了後の同runへの描画・ACKも設計に含める。[P9–P10](primary-notes.md#L15) [P12–P14](primary-notes.md#L21)
