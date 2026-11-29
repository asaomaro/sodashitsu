# 調査: 通常 TUI のタブ管理

## 調査の問い
- Q1: 既存の構成編集、PTY 所有、保存を再利用できるか。
- Q2: 描画した対象と実行を照合し、取消・結果不明・入力復帰を扱えるか。
- Q3: 追加・改名・終了のキーと確認画面に使える既存パターンは何か。
- Q4: 実 PTY と保存をどの既存 fixture で観測できるか。

## 判明した事実（変更前）
- F1/Q1: `crates/domain/src/operations.rs` の `Edit::AddTab` は workspace/cwd/shell を受け、一つの新規 tab/pane と UUID を生成する。名前は引数にない。`RenameTab` は label を保存し、`CloseTab` は optional `expected_pane_ids` の完全な集合一致を検査する。最後のタブを閉じると workspace も消え、残存構成へ focus を修復する。新しい構成・プロセス管理を作る必要はない。
- F2/Q1: `crates/domain/src/validate.rs::text` は文字列の byte 上限と NUL を検査する。空 label は許される。`crates/server/src/runtime/panes/topology.rs::apply_change_inner` は既存の構成検査、起動、保存、公開、終了と失敗処理を所有する。アプリ所有の制限もこの経路に残る。
- F3/Q2: `crates/protocol/src/local_tui.rs::TabFocus` は workspace/tab/pane、layout digest、表示 run 群を持つ。`runtime/http.rs::edit_displayed_terminal_tab` は session と connection grant を検査し、actor に渡す。`runtime/panes/hub.rs::edit_terminal_tab` は digest と可視 run を照合して既存 Edit を実行する。現在の action は Focus/ToggleZoom/Split のみ。Split は project_dir、なければ選択 pane の保存 cwd と shell を使用する。
- F4/Q2: `runtime/panes/hub.rs::terminal_tab_digest` は layout/zoom/terminal pane identity を対象とし、label を含まない。zoom の背後の run は可視 run proof の対象外。構成の照合と全 run の照合は同義ではない。汎用 workspace-operations API 自体にはこの表示 run proof がない。
- F5/Q2: `crates/tui/src/connection.rs::edit_displayed_tab` は local-only の JSON POST と timeout を扱う。サーバー受付後の応答喪失では更新の不成立を断定できない。更新の自動再送はできない。サーバーで最終 grant 検査が副作用の後に来る経路もあり、HTTP 失敗だけを副作用ゼロの証拠にしない。
- F6/Q2: `crates/tui/src/view/tab.rs::edit_displayed_tab` と `display_tab` は入力停止、既存 focus proof、接続交換、描画/ACK 後の復帰を結線する。`Signals::handle_action`、`is_boundary`、`handle_batch_action` は overlay と同じ read batch にある入力の境界を管理する。新しい画面・遷移にも同じ境界が必要。
- F7/Q2: `crates/tui/src/connection/tab.rs` の接続生成は現在 tab label を保持していない。`state_changed` は selection/project/waiting を扱うが、label 単独変更は表示更新にならない。`view/tab.rs::heading` は tab の短縮 UUID のみを表示する。改名の現在表示には label の読込みと変更通知、制御文字の無害化が必要。
- F8/Q3: 固定 TS 参照 `/workspaces/sodashitsu-main-live-assistant-agents` SHA `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/actions/TuiDispatcher.ts` は newTab、renameTab/confirmRenameTab、closeTab を実装済み。追加時の入力保留、追加後の選択、対象 UUID の固定が参考になる。`packages/client-core/src/keys/presets.ts` の既定は prefix+c / comma / &。Rust `crates/tui/src/input.rs` ではこの三つは未使用。
- F9/Q3: [tmux の公式マニュアル](https://man.openbsd.org/tmux.1) も c/comma/& を追加/改名/終了に割り当てる。command-prompt は初期値、カーソル編集、Enter 確定、Escape 取消、Ctrl+U 消去を備える。confirm-before の通常確認は y であり Enter は既定では実行しない。TS の条件付き終了確認と tmux の明示確認に差があるため、本 work の常時確認要件を優先する。
- F10/Q3: Rust `view/tab/agent_fork/branch.rs::Draft` は UTF-8 の文字境界を保つ編集、カーソル、取消を実装する。branch 固有の 128 byte 上限・検査はタブ名の規則ではない。既存 renderer は heading と画面の幅・端末制御文字を扱う。
- F11/Q4: `scripts/smoke_terminal_tab_navigation.py` は private server/native WS と実 outer TTY を使い、tab/pane/run と入出力を観測する。`smoke_terminal_default_launch.py` は通常起動と終了を扱う。`terminal_git_readiness.py` は initial ACK と実 PTY の一意な printf による準備フェンスを提供する。VT の完成フレームは `web/scripts/observe-tui.mjs` の既存 xterm headless で確認できる。

## 影響範囲 / 実装アンカー
- A1: `crates/protocol/src/local_tui.rs`、`server/src/runtime/http.rs`、`server/src/runtime/panes/{mod.rs,hub.rs}` — local wrapper と表示 proof。`TerminalTabEdit` は現在 Copy であり文字列 action を持たせる際は所有を見直す。
- A2: `crates/tui/src/{input.rs,navigation.rs,connection.rs}`、`connection/tab.rs` — action、local endpoint、接続と label metadata。
- A3: `crates/tui/src/view/tab.rs`、`view/tab/` — 操作画面、入力境界、確認対象、画面交換と復帰。
- A4: `scripts/smoke_terminal*.py`、既存 Rust の protocol/HTTP/hub/TUI tests — 隔離 fixture と拒否/実行/保存の証拠。新規 fixture の具体的なファイル名は design/tasks で確定する。
- A5: `docs/migration/progress.json`、`scripts/migration-progress.py`、親 work `tasks.md` — 受入後の台帳更新。現 T9.02 の残りは tab だけでなく workspace/pane 構造編集も含む。

## 実現性 / リスク
既存 actor/domain を通す薄い local wrapper と TUI 追加で実現できる。注意点は、終了確認中の構成変更、入力解禁前の run 差替え、更新後に接続を失った場合の結果不明、最後のタブ消失、停止タブの既存 navigation、label のみの state 更新である。

## 実装時の注意
- 元 TS/固定参照と稼働サービスは読取りのみ。全試験は専用 state/port/TTY。release target を再利用し debug target を作らない。
- 通常起動と明示 fixed-tab は異なる。remote の読み取り/選択は維持し、新しい三操作だけを要求前に制限する。
- 取消は未送信 draft の破棄。受付済みの actor 操作を取消したと偽らない。結果不明からの自動再送や遅延応答による予期せぬ focus 変更を避ける。
- CloseTab の pane 集合 proof を使う際、現在選択だけでなく確認対象の全 descendant pane を固定する。可視 run proof と隠れた pane の実行まで保証することを混同しない。
- 保存確認の再起動と「元の同じ生きた run へ復帰」は別シナリオにする。

## design への申し送り
- 追加は既存 AddTab の一操作とし、命名は既存 RenameTab を利用できる。追加と改名を偽の原子操作にしない。
- c/comma/&、UTF-8 draft、常時 y 確認・Enter は非破壊、最後のタブ終了の挙動、停止タブからの実行条件、label 長と JSON 上限を確定する。
- protocol/endpoint/戻り値、失敗と結果不明の区別、更新後の state 読取りと入力再開、各 task のファイル所有を implementation 前に固定する。
- 進捗基準を細分化する場合は、既存 remaining milestone の重みと範囲を維持し、基準版更新と今回の実受入増分を分ける。広い構造編集全体を本 work で完了扱いにしない。
