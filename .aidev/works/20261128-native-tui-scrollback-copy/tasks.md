# タスク · 通常TUIの履歴閲覧・選択・コピー

## 実装方針

通常TUIで履歴を開き、文字を選んで手元へコピーし、同じ現在の作業へ戻るまでを単一workで扱う。行投影・本文、入力・所有、通常入口の結合の3タスクで変更と検証を追い、タスクごとにローカルコミットする。利用者の操作と結合検証が一続きのため、subtask用のworkは設けない。 [要件](requirements.md) [仕様](design.md) [構造設計](architecture.md)

## 作業順序と依存関係

- `BufferKind` / `BrowseCommand` / `BrowseEffect` / `SearchStep` / `CopyCandidate` / `SelectionProof` / `VisibleBody` / `BodyGeometry` の共有契約を先に確認する。編集するファイルは下記の担当に限定する。未特定の編集ファイルは主担当が唯一の担当を確定してから並行編集できる。契約変更が必要になった場合は主担当が両側をそろえる。下の依存欄はソースとfixtureを準備するための開始条件であり、固定APIに沿ってコンパイルやチェック/コミットを待たずに準備を進める。 [ファイル責任と共有契約](architecture.md)
- 主担当が製品・テスト・fixtureの全ソースを凍結し、現行実装の経路、固定TSの該当ロジック、依存と外側端末の一次根拠を直接照合する。照合でソースが変わった場合は凍結し直す。主担当だけがCargoと製品の検証を実行する。凍結後に `pnpm --dir web build` を実行して配布assetを生成し、sourceとdistのハッシュを固定する。その後のCargoビルドにこのassetを埋め込む。 [埋込み元](../../../crates/server/src/runtime/assets.rs) [一次調査](research.md)
- T1–T3の全ソースがそろった最終の凍結候補を、全該当試験、2件の負対照、それぞれに対応する保存正例での再確認で検証する。ここを3タスク共通の検証条件とし、各差分の検証結果とT1/T2の独立taskcheckを確認してから、対象ファイルだけをタスク単位にローカルコミットする。T3の独立点検はcrossに含める。コミット済み差分の通常起動を作業フォルダ外の別worktreeで `aidev smoke` により確認し、crossと新しいコンテキストの最終独立レビューを記録する。途中pushとPR作成は行わない。 [リポジトリ規約](../../../AGENTS.md)
- 固定候補を更新した場合も、最終候補が同じ共通検証条件を満たす。マニフェストに変更した製品ソース・テスト/fixture・配布asset・バイナリの更新前後のハッシュ、影響範囲、再実行コマンドと結果を記録する。未変更範囲は、検証に使用した関連ソース・テスト/fixture・バイナリと配布assetのハッシュが最終候補と一致すると示せる既存結果だけを引き継ぐ。修正差分は再点検し、影響する試験を再実行する。変更が負対照か対応する正例の検証範囲に及ぶ場合は、その組を最終候補で再確認する。再実行はリポジトリ規約に沿って影響範囲に絞る。 [リポジトリ規約](../../../AGENTS.md)

## リスクと観測の境界

- 行内容の近似で全角送りの空きを識別すると実空白を失う。現在の厳密な必須フィールドをproducerとRust/Web consumerでそろえる。Webはサーバー埋込みassetを実ブラウザで起動し、ブラウザが受けた行フレームの値と実際の端末描画を観測する。 [一次調査F11](research.md) [利用者が見る場所での観測](../../conventions/e2e-observe-browser.md)
- 一つの物理readに入るバイト境界と連続入力を区別する。同read/分割の順序は実装と同じDecoder/Interactive経路へバイト列を直接渡すfixtureで固定する。描画/ACK中の漏れは通常起動の外側PTYと実稼働ペインの入力記録で判定する。XTestでマウスやキーを操作する実端末試験の時間間隔を、read境界の証拠に使わない。
- 同じpane/runをA/B両方に持たせる対照はViewerのfixtureで作る。通常起動結合では隔離A/Bに同じpane UUIDを割り当て、実起動で発行されたrunと機器識別子を記録する。実OpenSSH clientから隔離SSH fixtureを経由し、Bの製品側でWS/投影/PTYが動作する経路を使う。旧宛先の入力不達は実行ログで確認する。
- 外側のOSC 52送信と実クリップボードの保存を区別する。許可有/無は実Kittyと隔離X11 clipboardで検証し、値0、未応答、恒久状態、部分write/復元失敗は制御可能な外側PTY fixtureで再現する。全端末、他OS、OS helper、異なるマルチプレクサや許可設定との相互運用は該当する観測範囲だけを記載する。 [調査F8–F9と対照](research.md)

## テスト方針

- 既存release targetを再利用する。主担当は `cargo fmt -- --check`、`pnpm --dir web exec vitest run tests/protocol.test.ts tests/terminal.test.ts`、`cargo test --release --locked -p sodashitsu-terminal --test render`、`cargo test --release --locked -p sodashitsu-tui`、`cargo test --release --locked -p sodashitsu-server --test terminal_stream`、`cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl` の該当範囲を通す。Web assetの生成と固定はCargoによる製品の埋込みより先に行う。sandboxと端末の準備は隔離state/port/資格と既存fixtureを使う。
- 正例 `soda`、`sodactl` と変異に関係するテストバイナリを保存し、ソース・Web配布asset・バイナリのハッシュ、使用コマンドと終了コードを記録する。以降の製品E2Eは固定保存したバイナリから動かす。`SODA_SERVER_BIN=<正例sodaの絶対パス> pnpm --dir web exec playwright test browser.spec.ts -g 'current row metadata'` で現行行パーサを埋め込んだ配布ビルドを確認する。TUIは `./scripts/smoke --tui-scrollback-copy` の固定バイナリ経路と、通常入力・機器切替・画像の既存smokeを使い、関連する既存範囲の重複実行を避ける。
- 負対照は以下の2条件を別々に外す。主担当は、どちらの変異も同じ凍結正例ソースの個別コピーで作る。変更箇所と影響範囲を記録し、既存release targetで再ビルドした製品バイナリを変異ごとに分ける。同じ手順で意図した観測が失敗したことと生出力・終了コードを保存する。1件ごとにソースを凍結正例と `cmp` で照合し、source・dist・正例バイナリの全ハッシュを確認する。共有targetの生成先の `soda` も保存した正例バイナリに戻して照合する。保存済みの同一正例バイナリで対応シナリオを再確認してから、次の変異またはタスク単位の着地へ進む。 [負対照規約](../../conventions/regression-negative-control.md)
  1. **全角送りの空きの識別**。抽出で `wide_wrap_pad` を除く条件だけを外す。同じ桁数で折り返した `abc界` と `abc 界` を通常TUIから選び、許可済み実端末のクリップボードを読み、前者に実際には存在しない空白が混じったため期待bytes比較が落ちることを確認する。
  2. **閲覧終了後の復帰ゲート**。退出後の最新描画/ACKより前に通常入力を適格にできるよう、復帰待ちの入力ゲートの該当条件だけを外す。外側TTYへの描画を止められるfixtureと実稼働ペインを使い、最新表示の完了前に識別可能な通常キー/貼付けを入れる。解除後も含む実PTYログの照合が、復帰待ちに投入した内容の誤配送で落ちることを確認する。投入時点は描画/ACKの観測で同期する。

## タスク

- [x] T1: 現行の行メタデータと共有する本文モデルを実装する。
      対象: `crates/terminal/src/render.rs::{RenderRow,RenderCache::row}` と `crates/terminal/tests/render.rs`、`crates/tui/src/lib.rs`、`crates/tui/src/projection.rs::{Row,Snapshot,Buffer,RowKey}` と `projection/tests.rs`、新規 `crates/tui/src/scrollback.rs`、`crates/tui/src/screen.rs::{VisibleBody,visible_body,pane_body,pane_cursor,paint}`、`crates/tui/src/graphics.rs::plan`、`web/src/protocol.ts::{Row,row}`、`web/tests/{fixtures.ts,protocol.test.ts,terminal-history-trim-fixture.json,browser.spec.ts,terminal-file-links.test.ts}`。別の既存行fixtureの更新が必要な場合はT2/T3担当ファイルを除き、主担当が担当を確定する。参照は `crates/terminal/src/view.rs::BufferView::wrapped` と固定TSの `CopyTarget.ts`、`bufferText.ts`、`render/scrollbar.ts`。根拠は調査A1–A2、F2–F4、F11と構造設計「T1が提供する行・選択・検索」「T1が提供する描画の範囲」。
      依存: なし
      AC: AC1, AC2, AC3, AC5, AC6, AC-I2, AC-I3
      検証: 3タスク共通の凍結候補で全該当試験・両負対照と保存正例での再確認を終えてから、T1の結果を確認してコミットする。必須boolの生成で行末のnative継続/全角pad/空白を識別し、Rust/Web両パーサで欠落・型違い・矛盾を拒否する。固定TSとの対応に沿い、全角の左右と結合文字、実空白、wrap pad、折返し/ハード改行、逆方向と行選択、検索の次/前と上限、全行keyの失効とコピー上限を確認する。保持上限とリサイズで残存key、最大上端、レールが同じ範囲を指すこと、画像の行/列クリップと強調・カーソル・本文ヒットが一致することを確認する。埋込みWebのブラウザ試験を同じ責務に置き、行フレームと描画を観測する。
      点検: taskcheck。既存投影の予算、opaque key、必須フィールドの同時更新、セルの境界と共有viewport、検索/抽出の有界性を確認する。保持・検索・抽出の期待値は設計の予算表、既存投影・描画・画像の予算はRustの定義を参照する。 [予算と異常時](design.md#予算と異常時) [投影のBegin::valid](../../../crates/tui/src/projection.rs) [描画予算](../../../crates/tui/src/screen.rs) [画像予算](../../../crates/tui/src/graphics.rs)

- [ ] T2: 閲覧と現在入力の所有を切り替え、外側TTYのマウスとコピーを結線する。
      対象: `crates/tui/Cargo.toml` のUUID v4 feature、`crates/tui/src/{input.rs,input/tests.rs,interactive.rs,tty.rs,view.rs,view/tab.rs,view/tab/machine.rs,view/tab/machine/ownership_tests.rs}`、新規 `crates/tui/src/{input/scrollback.rs,view/tab/scrollback.rs}`。既存の起点は `Decoder::feed`、`Interactive::{route,ready,suspend_input}`、`Viewer::{present,resume_input,suspend_for_switch}`、`Terminal::{query_modes,enter,write_all,restore}`。参照は `TabConnection::{ack,input}`、固定TSの `CopyMode.ts`、`mouse.ts`、`mouseEncode.ts`、`modes/ScrollBar.ts`、`clipboard.ts`。根拠は調査A3–A5、F5–F10、F12と構造設計「T2が所有する現在性と入力」「T2が所有するコピーと外側TTY」。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 3タスク共通の凍結候補で全該当試験・両負対照と保存正例での再確認を終えてから、T2の結果を確認してコミットする。通常キー+マウスとdown/upの同read順序、起点自身のマウスを残した閲覧開始、同readに適格な境界候補が複数ある場合の先着優先、境界前後の不達、貼付け/UTF-8/CSI末尾の持越し不達を固定byteのfixtureで確かめる。分割SGRの先頭epochと完成epochが違う場合、既にキューへ入った座標が失効する場合の両方を確認する。通常アプリmode、Shift経路、座標の符号化、画像描画とACK中の復帰ゲート、A/B同Target、異なるrealm/WS/run、代替画面、検索取消/sequence失効、未受付コピーの破棄を確かめる。外側modeの借用/取得、値0/timeout/恒久・競合と部分設定を制御PTYで、OSC 52の0・一部・全部のwriteを進捗と復元で検証する。
      点検: taskcheck。先頭epochとreadの境界、最初の適格な境界の選定、単送信枠、復帰の画像/ACK、コピー受付とbyte進捗、排他的な外側モード集合の復元を確認する。

- [ ] T3: 通常入口の結合fixtureとsmoke、利用文書を整える。
      対象: 新規 `scripts/smoke_terminal_scrollback.py`、`scripts/terminal_scrollback_fixture.py`、`scripts/terminal_return_fence.py`（私設子プロセスのTTY write/read計測）、`scripts/smoke` の `--tui-scrollback-copy` と使用法、`.aidev/config.yml::smokeCommands`、`docs/tui.md`。参照は `scripts/smoke_terminal_machine_selection.py::main`、`scripts/smoke_terminal_inline_images.py::{default_scenario,tty_ack_fault,press,resize_window}`、`scripts/smoke_terminal_clipboard.py::x11`、`scripts/smoke_terminal_default_launch.py` と既存のWS投影/ACK tap。根拠は調査A6、端末の単独対照と構造設計「tasksへの申し送り」。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 3タスク共通の凍結候補で全該当試験・両負対照と保存正例での再確認を終えてから、T3の結果を確認してコミットする。固定 `SODA_TEST_FIXED_BIN_DIR` を指定したsmokeは絶対パスの保存正例を使い、Cargoを呼ばない。通常起動で隔離ローカル/登録SSH先の固有履歴・画像・選択を実Kittyと実PTYで観測し、キーだけの経路とホイール/レール/範囲/単語選択を実行する。縮小/拡大・出力追加・切詰め・通常/代替・機器/run変更・物理WS再接続と失効を組み合わせ、最新描画/ACK前入力と旧座標が届かず、復帰後の入力が同じ現在runに届くことを確かめる。1003/1006取得と、事前に1002/1016を有効にした実Kittyでの排他状態の復元を確認する。通常退出/Signal後のtermiosとPTY継続、許可有/無での実clipboard、無選択・取消・上限での番兵保持を記録する。端末が持たないmodeや部分OSCの強制はT2の対照と区別する。操作、対応範囲、OSC 52の保存を観測できない場合と未対応端末の制限を利用文書へ記す。主担当がVTE等の残範囲を親計画へ反映する。
      点検: crossと最終独立レビュー。証跡の入力元と観測範囲、隔離A/Bと実端末、通常入口、固定正例と負対照、コミット済み別worktreeの対象smoke、操作文書の一致を確認する。
