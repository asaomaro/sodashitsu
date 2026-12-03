# 調査：通常TUIの任意ファイル転送

## 調査の問い

Q1: 現行local/SSH転送の出力先仕様・所有と再利用箇所はどこか。Q2: TUIの入力/画面/機器境界へどう結線できるか。Q3: 手元ファイルを有界に読む経路と取消の制約は何か。Q4: 既存端末UIの確定・取消・復帰規範と試験起点は何か。

## 判明した事実

- F1: 固定TS HEAD176b20258b2082fa92b70abebc07e08e3023caefの`docs/tui-parity.md:159` W31は任意ファイルのドロップ/リンクを外側端末へ委ねている。H44（97行）と`packages/tui/src/image/ImagePaster.ts`は画像の転送で、任意ファイルの端末内UIではない。rootが一次照合しTSを変更していない。既存の同機能を移植したという説明はしない。[照合](primary-notes.md)
- F2: Rust `crates/protocol/src/dropped_file.rs` はDIRECTORY=dropped-files、一件256MiB、入力名512bytes/保存名200bytes、canonical UUIDのsoda-dropディレクトリーを定める。`FileName::from_header`はbase64url no-padのcanonicalを検査する。`DropDirectory::file_path`は絶対UTF8/4096bytes/制御文字を検査する。
- F3: `crates/server/src/runtime/http/dropped_file.rs::receive` はPOST `/api/v1/panes/{id}/dropped-file`、認証、soda-connection-id/soda-run-id、宣言長とsoda-file-nameを検査する。actor付きremote serverへのHTTPは拒否する。同fileのrejectionはinvalid/limit/unauthorized/changed/busy/timeout/storage/unknownを区別する。従ってTUIのlocal画像POSTへ任意file全量Vecを載せず、local任意file入口を使える。
- F4: `crates/protocol/src/dropped_file/remote.rs` はbegin/chunk/commit/cancel、chunk256KiB、request360KiB、control2KiB、hold_ms1〜20000と正確なparamsを定める。`crates/server/src/runtime/ws/dropped_file.rs::Screen::accept`はTerminalClient actorだけを許可し、通常local WSへの同methodは拒否する。WS `ws.rs:1819` はfile専用chunk128/s・control64/sを使う。
- F5: `crates/server/src/runtime/dropped_files/ingress.rs::admit_remote` はactorのterminal session、現在性、connection、agentのworkspace/pane/run binding、実conversation_scope、deadline/Stopと共通permitを束縛する。`panes/work_binding.rs::BindingScope::publish_run`は実効果時のattachment/runを再検査する。保管worker/supervisorは実settlementまで枠を持つ。新しい任意ファイル用server権限や保管形式は不要。
- F6: 既存Rust版Vue `web/src/dropped-file.ts` は8件/合計256MiB/20秒、厳格な保存path、単引用と内部quote escape・末尾空白、最新input modeによるpasteと8192bytes制限を持つ。`web/src/client.ts::remoteFile`はbegin→最大4chunk in-flight→commit、112chunks/s、単調専用ID、cancelとunknownを扱う。`prepareFile`が複数ファイルと確定済み先頭列を保持する。rootは実sourceを直読し、仕様の再発明を避ける参照とする。
- F7: `crates/tui/src/connection.rs::Endpoint::open_socket`はremote時に現在MachineRoute/LocalSocketを介したWSを開き、`connect_http`はremoteを拒否する。`connection/machine.rs::{RemoteCapabilities,parse_scope}`はworkspace/terminal/git_readだけをboolへ出している。dropped-file capabilityは`crates/machines/src/control.rs`の既知広告であり、TUI側の明示boolと検査を追加する必要がある。HTTPをAへfallbackする経路は作らない。
- F8: `crates/tui/src/connection/tab.rs::TabConnection::receive`は一つのsocketでframe/入力reply/管理replyを処理し、未所有replyはprotocol失敗となる。新しいremote file laneはphysical接続と返信ID・容量・取消後の後着返信を明示所有する必要がある。現在graph forms/reads、inbox/questionsの相関と通常controlのpendingを上書きしない。
- F9: `crates/tui/src/interactive.rs::Interactive`は有界な共通入力列、working jobとACK待ちを持つ。`clipboard_input`は単一画像pathを現在modeで変換し、`clipboard_failed`は保持を解く。`view/tab.rs::{send_input,active_target,finish_clipboard}`は描画・ACK済みactive runとmachine realmを照合する。通常TUIのremote画像pasteは現在明示拒否される（send_input）。この既存拒否を任意file転送の非対応と混同しない。
- F10: UI規範は既存端末部品を三つ照合した。`view/tab/pane_transfer.rs::Editor`は候補→確認→y確定/Esc取消、寸法不足なら確定不可、一read末尾を消費する。`view/tab/pane_management.rs`は現在witnessと単独y確認、復帰先の再描画とACKを保持する。`view/tab/git.rs`は画面階層から段階Esc・古い依頼/機器境界の無効化を行う。新しいファイル画面はこれらの共通pause/write_overlay/復帰規範を使い、WebのDOMやGUI chooser規範をそのまま持ち込まない。
- F11: `crates/tui/src/input.rs`のprefix一覧（713行以降）ではf未使用。`input/extended.rs`のallowlistとtoken/paste/mouse routing、`interactive.rs::Signals`と`view/tab.rs`のoverlay dispatchを同時に結線しないとlegacyキーのみ動く不整合が起こる。既存のグラフと通知の実TTYfixtureが入力隔離と同run復帰の起点となる。
- F12: `crates/tui/Cargo.toml`はrustix fs/process、tokio process/io-util/syncを既に持つがtokio fsを直接有効にしていない。`crates/persist/src/operation.rs`は有界blocking poolと取消/settlementを持ち、冒頭は「Started syscalls cannot be aborted」と明記する。安易なspawn_blocking abortをファイルreadの完了回収と呼ばない。`persist/file.rs::BoundedFile`はprivate ReadPolicyに加えread/read_stable/read_window_stableを持つが、任意ユーザーファイルのstreamingと同一ではない。通常fileのFD検査、有限chunk、取消後のowner/枠を設計で確定する。

## 影響範囲

主にtuiのfile source/client、tab connection、machine capability、interactive/inputと通常tab view。serverの現行API/保管/relay型は再利用し、新しいwireや許可拡大を前提にしない。Webは参考と回帰でありUIを作り直さない。必要な依存featureの追加は既存lockの範囲とする。

## 実現性 / リスク

localとSSHの保管/relayは既に受入済みで、通常TUIのproducerと入力所有を加えれば到達できる。ファイル全量Vec、通常管理20/sへのchunk流用、期限後の未所有replyによる接続破壊、UIのconfirm同read末尾漏れ、取消後read workerの無制限増殖が主要リスク。選択中に対象が交代した場合も、見た目のUUIDだけで同じ機器やrunとしない。

## 実装アンカー

- A1: file source/streaming（新規tui module。既存`clipboard.rs`はhelper取消、`Cargo.toml`/rustix fs/process、`persist/operation.rs`は所有とsettlement参照）。具体的なsource worker方式はdesignで決定する。
- A2: transport `connection.rs::{Endpoint,open_socket,connect_http}`、`connection/clipboard.rs`（local HTTP driver ownership参照）、`connection/tab.rs::{TabConnection,receive,input,clipboard_target}`、`connection/machine.rs::{RemoteCapabilities,parse_scope}`、`protocol/dropped_file{,/remote}.rs`。
- A3: input/UI `input.rs::{Action,Overlay,action}`、`input/extended.rs::ExtendedKey`、`interactive.rs::{Signals,Interactive,Job}`、`view/tab.rs::{Viewer,send_input,active_target,write_overlay,resume_paused_tab}`、新規`view/tab/file_transfer.rs`。
- A4: 実TTY `scripts/smoke_terminal_agent_graph.py`と`smoke_terminal_agent_fork.py::LocalTap`、既存`smoke_terminal_tab_input.py`、実SSH `machine_question_fixture.py`/`smoke_terminal_agent_graph_entry.py`、Web転送 `web/tests/terminal-dropped-file.spec.ts`、`scripts/smoke`とdocs/tui.md/machine-bridge.md。

## 実装時の注意

作者READ+EDITのみ、rootが一次照合・整形/全実行・固定manifest・aidev/Git/checkmarksを担当し、実行前に全作者をSTOPする。Cargoは既存release --locked、fmt --all禁止。関連試験後の二重全量実行を避ける。負対照はsetup失敗でなく旧通常の実assert失敗と同じ保存済み修正pair再通過。新しい経路の試験も単体を実TTYの代用にしない。

## design への申し送り

初回はパス入力/追加・削除→対象/サイズ確認→明示送信という一つの画面、prefix+f/Escで完結させる。転送中の通常入力と取消は同じTTYで一意に区別し、入力列・元runと復帰の契約を具体化する。local streaming bodyとremote laneを同じ結果型へ揃え、known prefix/unknown/取消/期限/失効を区別する。source方式とFD変更検出、後着replyの退役と容量をdesignで閉じてから実装へ渡す。サブシステムごとにworkを増やさず、local/SSH/実利用の三〜四task程度にまとめる。


## Root設計時の一次追補

- F13: Linux版`crates/server/src/bin/soda.rs::main`（171行）はargs読込み後175行で通常launchへ分岐する。非UIの私有source子を採用する場合、その前に限定dispatchを置ける（実装済みではなく設計上の配置候補）。`crates/pty/src/linux/owned.rs:485,547`は既にprocfsのFD列挙と固定FDのcwdを使用する。
- F14: 手元の固定rustix1.1.6 sourceの`backend/linux_raw/fs/types.rs:216,242,245`にNONBLOCK/PATH/CLOEXEC、`fs/fd.rs:156`にfstatがある。Linuxの[open(2)](https://man7.org/linux/man-pages/man2/open.2.html)でO_PATHによるFD上のfstat、[proc_pid_fd(5)](https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html)でFD参照の再openと元fileの権限検査をrootが確認した。保持したO_PATHをregular検査後procfs経由で再openし、dev/ino/type再照合する方式はこれらからの設計上の推論。procfs不足は明示拒否し、権限を迂回しない。NONBLOCKがregular fileのI/Oを非blockingにするとは主張しない。
- F15: 手元の固定tokio1.54.1 `process/mod.rs::Child::start_kill`（1247行）はSIGKILL開始だけでwaitせず、`Child::wait`（1379行）で回収する。既存`crates/tui/src/clipboard.rs::capture`（246行）はstart_kill+waitを実装する。ファイルsource子を採用してもkill_on_dropだけで完了扱いにせず、実waitまで一つのowner/枠を保持する。OSで中断不能のI/Oの即時回収は保証できない。

- F16: root追補。`view/tab.rs::pause_for_overlay`（2647）は`::suspend_for_switch`（2604）を呼び、`Interactive::begin_switch`で既存入力列を破棄する。従ってfile画面を開く前の同read通常キーの保持は、そのままpauseを呼んで実現できない。既存`Interactive::{read_batch,route_batch_action}`とViewerのphysical batch（1361/1375/1616行）を使い、開く前に既に受理した列の送出/ACKを終える入口ゲートを設けてからpauseする必要がある。新実装の設計事項であり、現行overlay全般を変更する理由にはしない。
