# タスク · 独立 TUI の端末内画像

## 実装方針

画像・文字を読み、同じ run へ入力する流れを一つの work で受け入れる。画像の取引・描画計画、TTY と接続への結線、実端末の観測を 3 タスクに置く。単体の資産処理や出力形式だけでは通常入口の受け入れが成立しないため、subtask や形式別の work に分けない。 [要件](requirements.md) [設計](design.md) [構造設計](architecture.md)

## 作業順序と依存関係

- 確定した構造設計を基に、編集範囲が重ならないタスクは準備を並行できる。T1 は `Projection::with_graphics`、`VisibleBody`、`graphics::plan` と型・引数・所有形の具体シグネチャを先に T2 へ共有する。署名の調整は合意後に双方をそろえる。タスクの `依存` は準備の着手条件。製品と試験を実行する条件は次項でそろえる。
- 3 タスクの製品・試験ソースを凍結し、主担当が外部原典、固定 TypeScript、依存と照合する。その候補を単一の Cargo 担当が既存の release target に対して `--release --locked` で一括検証する。T1・T2 は個別の独立 taskcheck、T3 は全体の cross で点検する。検証と点検後に主担当がタスク単位のローカルコミットと台帳を確定する。全 Rust 移行完了まで push を待ち、履歴を保つ。 [リポジトリ規約](../../../AGENTS.md) [前作業の検証順](../20261128-native-sixel-cli-images/tasks.md#点検とテスト方針)
- D12 による T2・T3 の追補は設計・構造設計の独立点検、全体の cross と独立最終レビューで確認する。固定 v3 の試験結果と R4 の失敗、端末単独の対照を記録に残し、修正後の製品・試験ソースで凍結候補を作って関連 TUI 試験・製品 build・実端末検証を行う。 [判断 D12](decisions.md#d12--xterm390-の-sixel-は既定で有効にせず制約を明示して選ぶ) [保持枠の証跡](evidence/xterm-slot-observations.README.md)

## リスク / 留意点

- 現行ワイヤ、通常入口、文字取引、入力所有を保つ。端末判定・モード照会・画像の中断後処理と、画像単体の検査失敗を別に検証する。画像のグローバルな予算、外側画面の所有、同じ run の画像再利用は T1・T2 の独立点検で追う。 [画像の寿命](architecture.md#画像の寿命) [書き込みの所有](architecture.md#書き込み途中の所有と後片付け)
- 実端末、Xvfb、サーバー、実 PTY と試験用認証は隔離する。既存のユーザー・マウント・ネットワーク名前空間の起動補助を使い、新しい一時ディレクトリ・認証・競合しないポート・シナリオごとの nonce を割り当てる。稼働中のサーバー、PTY、資格情報、実 state は触らない。端末バイナリと依存は分離された検証入力として渡す。 [試作の出所と観測](evidence/research-observations.README.md)

## テスト方針

- `cargo fmt -- --check` と `cargo test --release --locked -p sodashitsu-tui`、端末画像配送・文字取引の関連 server／terminal 試験を一度ずつ行う。同じ単一 Cargo 担当が、凍結済みの全製品・試験ソースから `cargo build --release --locked -p sodashitsu-server --bin soda` を一度行う。既存 release target の正例 `soda` とテストバイナリを別の保存先へコピーし、ソースのハッシュ・実コマンド・終了・バイナリの SHA-256 を固定してから既存 TUI smoke、新しい画像 smoke、負対照に進む。作業外 worktree では固定コミットと同じ固定バイナリで対象を絞った正式 `./scripts/aidev smoke` を行う。必要な一時設定は復元して `cmp` を取り、同じ全体単体・配布ビルドを繰り返さない。
- 実 Kitty 0.32.2 と Xterm 390 を Linux X11 の隔離 fixture で起動する。Kitty は既定設定を使う。Xterm は `allowWindowOps:true` と確認済みのモードで、明示 Sixel と既定の文字表示の両方を検証する。画像・印・前後の文字は実端末ウィンドウの画素と、nonce を含む対応した表示状態を観測する。setup 用 WS で fixture を準備し、描画完了は対象 TUI の画素と実際の `terminal_commit`／`pane_ack` を別々に記録する。入力の成功は対象 run の実 PTY が記録したバイトで確かめる。機能検証中は補助診断として、操作段階と Rust client/server の PID ごとの PSS／RSS（`smaps_rollup`、kB）を、外側端末や補助プロセスと区別して記録できる。合否は機能を観測して判定する。 [利用者が見る場所での観測](../../conventions/e2e-observe-browser.md) [実端末の観測条件](research.md#外側端末での直接観測q3)
- 画像欠落で旧画素を消す条件と、画像・カーソル末尾の実 write を待つ ACK 条件を負対照の起点とする。固定正例のソース、製品・試験バイナリを保存し、独立した候補で関連する製品条件だけを旧挙動に戻してビルドする。同じ試験で観測すべき失敗と終了コード・生ログを保存し、対象ソースを `cmp` で復元確認して固定正例で再確認する。修正が生じた場合も、捕まえるべき製品条件に対応する負対照を置く。 [回帰の負対照規約](../../conventions/regression-negative-control.md)
- 全タスク後に cross と全差分の独立最終レビューを実施する。固定コミットの外部 smoke、実端末で観測した成功・制限・失敗、関連単体試験を記録する。指摘に伴う修正は同じ箇所を再検証し、修正差分を別コンテキストで再レビューする。

## タスク

- [x] T1: 同じ投影取引で画像を確定し、既存の本文範囲から画像と印を計画する。
      対象: `crates/tui/src/lib.rs` の Linux cfg、`projection.rs::{Commit,Projection::commit,Snapshot}` と `projection/tests.rs`、`screen.rs::{viewport,paint,pane_body}` と共通 `VisibleBody`、新規 `crates/tui/src/graphics.rs` と必要な `graphics/` 配下の `GraphicsBudget`、`ChargedPng`、`GraphicsSnapshot`、`GraphicsPlan` と単体試験、`crates/tui/Cargo.toml` の Linux 直接依存と `Cargo.lock` の `sodashitsu-tui`。参照 `crates/terminal/src/render/images.rs::RenderSnapshot::graphics`、`crates/server/src/runtime/ws.rs::finish_display`、生産側 `valid_png` / 根拠は調査 A1–A4、A8、A11、A13、構造設計「インターフェース / データモデル」。
      依存: なし
      AC: AC1, AC3, AC5, AC7
      検証: 正常・欠落・構造不正・不正 PNG の commit、既存文字の厳密性、付加チャンクを持つ有効 PNG、通常履歴と代替の画像行の差し替え、完全表示・画面端・穴・印、両形式の出力上限と透明を確認する。同一購読・同 ID・寸法・元 PNG の完全一致だけで資産を共有し、変更や別の購読・run と分離すること、元と正規化 PNG の 8 MiB 全体枠と最終参照での解放、旧・新メタデータ会計を確認する。
      点検: taskcheck。取引の所有と画像失敗の分離、共有予算と解放、可視セルと印、Linux cfg と文字経路を点検する。

- [x] T2: 既存の単一・タブ操作へ能力確認、画像購読、描画と TTY の後片付けを結線する。
      対象: `crates/tui/src/tty.rs::Terminal` の enter・write・restore と画像所有、`input.rs::{Decoder,terminal_report,string_token}` と入力試験、`connection.rs::{Endpoint::open,Reader,Writer}`、`connection/tab.rs::{Endpoint::open_tab,send_projection_control,receive,ack}`、`view.rs::{run_target,TerminalSession,Viewer,Controls}`、`view/tab.rs::{Viewer::present,redraw,reconnect,pause_for_overlay,resume_paused_tab,pick_workspace,write_then_ack}` と同じ編集範囲の結線試験 / 根拠は調査 A2、A5–A10、A13、構造設計「処理フロー / シーケンス」。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC7
      検証: 未設定・auto の Kitty 候補、明示 `sixel` の Xterm 候補、既定 Xterm・off・未知の設定値・候補外の組み合わせ・tmux 等の中間層で画像向け問い合わせの有無を確認する。Xterm の明示 Sixel は能力・モード・実セル寸法が揃った場合だけ画像を購読し、候補なしや未知能力では文字のみ購読する。単一初回の enter と購読順、切替・同 run 復帰でのフラグ継承、分割・遅延応答と操作用・閲覧専用のキー分離、SIGWINCH A→B→A と timeout、overlay 二経路を確認する。Sixel の全体再描画で今回以外は ACK 済みだけを選び、論理フレーム部分失敗・失効・期限切れでは ACK と入力準備を進めず、対象画像を回収する。正常時は本文・画像・カーソル書き込みの末尾と ACK の順を観測する。
      点検: taskcheck。同じ FD の読み手、外側画面と ID 所有、対象世代・期限・各書き込みの中断、ACK と入力、既存の画面復元を点検する。

- [x] T3: 実 Kitty と実 Xterm で製品 TUI の通常入口を検証し、利用手順へつなぐ。
      対象の追補: `scripts/smoke_terminal_viewer.py::main` の拒否・早期終了と正常モードの購読回数検証。既存関連試験の原失敗・実回数診断による最小修正であり、別タスクへ分割しない。根拠は判断 D13。
      対象: 新規 `scripts/smoke_terminal_inline_images.py` と内側 PTY の入力 fixture `scripts/terminal_inline_image_fixture.py`、`scripts/smoke` の先頭 `case` に置く `--tui-inline-images` と使用法、`.aidev/config.yml::smokeCommands`、`docs/tui.md` の端末内画像。再利用の起点は `scripts/smoke_terminal_viewer.py::{fixture,login,query_session,management_tap,screen}`、`smoke_terminal_input.py::{create_pane,requests,restored}`、`smoke_terminal_clipboard.py::{x11,terminate}`、`smoke_terminal_local_attach.py` の隔離ローカル起動、`smoke_terminal_tab_reconnect.py` の切断注入、`native_ws.py::WebSocket` / 根拠は調査 F8–F9、A13、設計の AC 対応、実端末とモード照会の証跡。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7
      検証: Kitty の既定設定と Xterm の `SODA_TUI_IMAGES=sixel` で通常起動、明示単一と分割タブ、二つの色・位置、同 run へのキー、閲覧専用の無入力、上書き・穴・縮小・拡大・退避、購読再確立・run 交代・退出を固定製品で観測する。Kitty の同 ID と Xterm の同色レジスタの比較画像を通常画面に描く。Kitty と、実描画回数を保持枠の非枯渇範囲に抑えた短い明示 Sixel の試験では、終了後の呼び出し元の赤画像の残存と TUI の青画像の消去を画素で確認する。明示 Sixel の長い通常起動の試験では、終了後の通常画面の文字の目印の復元と TUI の青画像の消去を必須とし、赤画像の観測値も制限とともに記録する。別途、実 Xterm を既定設定で通常起動し、画像購読と画像出力がなく、文字・同 run への実入力・終了後の赤画像と文字の復元が成立することを観測する。off・tmux の文字表示経路も両実端末で観測する。不正や予算後の正常出力、履歴行と代替画面の対応は関連の投影・TTY fixture の記録と照合する。外部起動と負対照も確認し、利用文書に設定・検証範囲・Xterm の保持枠の制限を示す。
      点検: cross と独立最終レビューで、実画面の観測、試験の隔離、証跡、通常入口と利用手順を確認する。
