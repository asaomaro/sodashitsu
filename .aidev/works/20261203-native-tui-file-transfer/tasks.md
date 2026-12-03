# タスク：通常TUIで現在の端末へファイルを送る

## 実装方針

手元のパスを指定・確認し、現在のlocalまたは登録SSHの端末へ送り、保存済みパスを同じrunで使って通常入力に戻るところまでを一つのworkで受け入れる。読取と通信の境界、通常TUIへの結線、実経路と利用手順を三つのタスクで進める。各部品だけでは利用者の一連の操作が成立しないため、subtaskには分けない。 [要件](requirements.md) [仕様](design.md) [構造設計](architecture.md)

## 作業順序と依存関係

下の `依存:` に従う。主担当が一次資料と依存を確認し、ソースと実行条件を固定する。実装担当は変更と試験の準備を終えて実行前に停止する。主担当が検証、工程記録、チェック更新、Gitを担当し、各タスクを必要な独立点検後にローカルコミットして作業ブランチへpushする。アンカー外の調査・変更が必要になった場合は場所と理由を申し送る。 [PJの進め方](../../../AGENTS.md)

## リスク / 留意点

- 読取子の一枠は通常TUI一回の起動が実waitまで所有する。正常終端、検査・読取失敗、確認から編集へ戻る操作でもsourceを片付ける。正常なsource終了後も未受領のHTTP保存応答、SSH commit応答、貼付応答と結果の所有は続く。source回収と束失効の区別をT1/T2の境界、結合検証、独立最終レビューで確認する。 [決定 D7–D8](decisions.md)
- 開く前の同read先頭の入力は全件送信し、元runの未応答が0、既存列が完全に空になってからpauseする。送信・貼付・保留入力は現在の選択、scope、物理接続、paintとACKを根拠に許可する。8192 bytesを超える場合の未貼付の行と、貼付を送出して入力結果不明の行を区別する。 [決定 D5–D7](decisions.md) [根拠 F16](research.md)
- 既存の保管、認可、SSH中継、Webと画像clipboardのwireを使う。T3で製品の修正が必要になった場合は該当するT1/T2へ戻し、その差分の検証と独立点検を通してから配布候補を固定し直す。

## テスト方針

- 主担当がソース固定後、`cargo fmt -- --check` と対象crate／結合範囲の `cargo test --release --locked` を既存release targetで実行する。 `cargo fmt --all`、debugビルド、workごとの全量target増設、同じ差分への全体スイートの重複を避ける。T2までの製品候補から通常の `soda`／`sodactl` をビルド・保存し、ビルド入力、両バイナリの絶対パス・SHA・modeを記録する。
- 実TTYと実OpenSSHの試験は隔離したHOME・state・ポート・資格・必要な名前空間を使う。次のキーは外側TTYに描画された案内を観測してから送り、入力再開は実際の宛先PTYが受けた新しい入力と同じrun/PIDで判定する。別接続はfixtureの準備や状態観測に使える。Web回帰はブラウザー自身の描画・フレーム・要求を観測する。 [観測の規約](../../conventions/e2e-observe-browser.md)
- 旧通常pairは `.git/aidev-notification-fixtures/tui-file-transfer-primary/baseline-normal-reference-v1.json` の固定v18の記録にSHA・modeを照合する。同じ利用操作を走らせ、新しいファイル送信の識別assertが実際に落ちた生出力を残す。正例に保存した同じ修正pairを再び使い、同じ操作が通ることを確認する。後続の不具合修正に回帰テストを足す場合も、修正だけを外した成果物で期待箇所が落ちることと、復元後に同じ保存済み正例が通ることを記録する。 [負対照の規約](../../conventions/regression-negative-control.md)
- T3は試験・正式入口・利用手順の差分を `cross` に含める。実経路の試験をコミット後、固定pairを使ってコミット済み別worktreeから正式 `./scripts/aidev smoke` を通す。主担当が結合検証、独立最終レビュー、指摘修正の再点検とstrict検査を通し、 `T9.03.file-transfer` の台帳・親台帳を同期する。台帳checkと前回JSON比較を記録し、履歴を保つ `--no-ff` のmain統合とpush後に次の利用単位へ進む。 [固定台帳](../../../docs/migration/progress.json)

## タスク

- [x] T1: 有界な手元読取と現行local/SSHの保存クライアントをつなぐ
      対象: `crates/tui/src/file_source.rs`、`crates/tui/src/connection/dropped_file.rs`（追加）、`crates/tui/src/lib.rs` のモジュール登録、`crates/server/src/bin/soda.rs::main` の内部入口、`crates/tui/src/connection.rs::Endpoint::{open_socket,connect_http}`、`crates/tui/src/connection/tab.rs::TabConnection::{request_id,receive}`、`crates/tui/src/connection/machine.rs::{RemoteCapabilities,parse_scope}`。参照 `crates/tui/Cargo.toml`、`crates/tui/src/connection/clipboard.rs::Endpoint::post_image`、`crates/protocol/src/dropped_file.rs`、`crates/protocol/src/dropped_file/remote.rs` / 根拠: research A1・A2、F2〜F8・F12〜F15、architecture「手元ファイル」「保管」「WS相関」
      依存: なし
      AC: AC1, AC3, AC4, AC5, AC6
  - 同じバイナリの内部読取子、通常ファイルのFD固定と全件の再検査、限られたpipe往復とkill／waitを実装する。空と末尾の確認、変化・上限超過、部分pipe readからの再poll、一枠の回収を狙った試験で押さえる。
  - local HTTPは既存grantと小さなストリーミングbody、SSHは現在の物理WSと明示された能力を使う。一回のpull、既存のbegin/chunk/commit/cancel、既知の保存結果と不明の区別、共有IDの消費・退役・有界性をclient／transport試験で確認する。遅延返信が通常のframe／入力・管理返信を奪わないことと、退役枠が塞がっても通常入力は進められることを確認する。読取・通信所有の独立 `taskcheck` を掛ける。

- [ ] T2: 通常TUIで選択・確定・取消・結果・同じrunの入力復帰を完成させる
      対象: `crates/tui/src/view/tab/file_transfer.rs`（追加）、`crates/tui/src/{input.rs::{Action,Overlay,route_key},input/extended.rs::ExtendedKey,interactive.rs::{Interactive,Job},view.rs::run_target}`、`crates/tui/src/view/tab.rs::{Viewer,handle_normal_outer,active_target,publish_frame,pause_for_overlay,write_overlay,resume_paused_tab,send_input,suspend_for_switch,reconnect,display_tab}`、`crates/tui/src/view/tab/machine.rs::{drive,attach_viewer}`。参照 `crates/server/src/bin/soda/launch.rs` の `view::run_workspace_tab` / 根拠: research A3、F9〜F11・F16、architecture「選択と入力」「結果」「処理フロー」、decisions D5〜D8
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 通常起動だけにprefix+fの編集・確認・結果と転送中の取消を結線する。先行入力排出、旧read末尾・分割貼付や修飾キーの隔離、描画ACK後の予約、期限・失効とTUI全体の読取子回収を実装する。接続交代では子の一枠を保持し、旧束と旧入力を新しい端末から隔離する。
  - 保存確定済みパスを入力上限に収まる完全な先頭列で一度貼る。通常キーは後続の既存列へ戻し、ACK喪失では送出対象行だけを入力結果不明とする。通常終端でのsource回収後も保存・入力の返信を処理するケース、押し直しや検査失敗・編集復帰後の再検査、取消／失効／応答の順序をTUI試験で押さえる。状態・入力所有の独立 `taskcheck` を掛ける。

- [ ] T3: 通常配布pairの実経路、負対照、正式スモーク入口と利用手順を揃える
      対象: `scripts/smoke_terminal_file_transfer.py`（追加する実経路の入口）、`scripts/smoke_terminal_tab_input.py`、`scripts/smoke_terminal_agent_fork.py::LocalTap`、`scripts/smoke_terminal_agent_graph.py`、`scripts/machine_question_fixture.py`、`scripts/smoke_terminal_agent_graph_entry.py` の再利用箇所、`web/tests/terminal-dropped-file.spec.ts`、`scripts/smoke`、`.aidev/config.yml::smokeCommands`、`docs/tui.md` と `docs/machine-bridge.md` / 根拠: research A4、architecture「tasks への申し送り」、design「受け入れ基準との対応」
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 両方の通常起動を使い、local／登録SSHでパス入力、確認、保存バイト／順序、同run/PIDでの貼付と通常入力を観測する。空・名前の境界・同名・256 MiBと、非対応SSH、取消・失効、実際の宛先への誤入力防止を既存fixtureに沿ってまとめて確認する。状態・通信の全組合せはT1/T2の限定試験を利用する。
  - 既存通常端末、画像clipboard、質問・グラフ、Web local/SSH転送を関連試験で回帰確認する。旧通常pairの失敗と保存済み修正pairの通過を記録し、コミット後の正式スモークにつなぐ。使い方、能力・入力予算・取消と結果表示を文書に記載し、試験・手順を `cross` と最終レビューで点検する。
