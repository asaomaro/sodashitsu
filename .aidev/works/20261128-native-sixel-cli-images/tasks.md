# タスク · 実 CLI の Sixel を現行端末で表示する

## 実装方針と順序

DCS と画像の core、実セル寸法、実 CLI の結合検証を3タスクに置く。各タスクは確定済み API を基に別ファイルで準備する。実行は、ローカル／SSH／専用窓を含むソースと試験をそろえてから合同で行う。作業単位は一つとし、subtask は作らない。 [設計](design.md) [構造設計](architecture.md)

## 点検とテスト方針

- 主担当が外部原典・固定 TypeScript・依存と、凍結した実装・試験ソースを照合してから、単一の Cargo 担当が既存 release target で `--release --locked` を順に実行する。検証、必要な独立点検、タスクごとのローカルコミットまでを担当範囲ごとに確定し、チェックと承認は主担当が記録する。全移行完了まで push しない。 [リポジトリ規約](../../../AGENTS.md)
- `./scripts/smoke --terminal-vendor` の4構成を全件、既存の端末・server の VT／OSC 1337／Kitty・期限・所有の関連試験と、resize・画像の関連 Web 単体を実行する。既存 vendor の `no_std` も含め、終了コードと件数を構成ごとに残す。固定配布候補の Cargo／Vue ビルドや全単体は重ねない。
- DCS の確定・取消と実セル寸法の初回／同列行更新など、回帰を検知すべき製品条件に負対照を掛ける。正例の binary／配布候補と対象ソースを保存し、元に戻す箇所だけを隔離して再ビルドする。同じ試験での失敗、生ログ・終了コードと復元の `cmp`、固定正例の再確認を残す。E2E は描画とブラウザー操作を観測し、試験ログで代用しない。 [回帰の負対照規約](../../conventions/regression-negative-control.md) [E2E の観測規約](../../conventions/e2e-observe-browser.md)
- 実 Chafa／PTY と Chromium、実 OpenSSH、実 X11 Wry/WebKitGTK で、選択中の画面の画素・文字、履歴、同じ run へのキー入力、別の pane/run/接続との分離を確認する。CLI の終了、採取 bytes・寸法・比較色と、実表示・commit/ACK・失敗時の証跡を区別して保存する。入力 fixture は既知の単色 PNG とし、期待画素を Chafa の量子化から求める。
- コミット済み候補の test 工程で、作業外の別 worktree から対象を絞った正式 `aidev smoke` を行う。必要な一時設定は `finally` 相当で元の bytes に戻し、同一性を確認する。既存 release target と固定配布物を再利用し、実稼働サーバー・PTY・state と旧作業の生成物に触れない。全差分の独立最終レビューを行い、修正差分は再検証・再レビューする。 [前作業の外部起動記録](../20261128-native-kitty-cli-images/test-result.md#起動確認test再開後)

## タスク

- [x] T1: DCS の routing と保留を所有し、対応する Sixel を検査・描画して既存 PNG セルへ確定する。
      対象: `third_party/vte/src/ansi.rs::{ProcessorState,StatusRequest,Performer,Handler}` と同ファイルの試験、`third_party/alacritty_terminal/src/event.rs::EventListener`、`src/term/mod.rs` の `Handler`・`graphics_deadline`・`expire_graphics`・`cancel_graphics`・`resize`・`reset_state`・`set_private_mode`・`unset_private_mode` と試験、同 kernel の `src/term/sixel_graphics.rs`（新規）、`inline_image.rs`・`kitty_graphics.rs` の共通生成・資源と試験。既存 DCS 終端は `third_party/vte/src/lib.rs::{change_state,advance_dcs_passthrough}` を参照 / 根拠は調査 A1–A3、構造設計「構成と責務」「入力、取消、確定の順序」
      依存: なし
      AC: AC1, AC4, AC5
      検証: DCS/DECRQSS 識別、分割 ST と取消、実描画域・最終帯・RGB/HLS・背景と透明余白、反復と資源上限、失効後の回復、Kitty 優先と共有画像枠を vendor 単体と固定候補で確認する。
      点検: taskcheck。パーサー／画像の所有、確定順序、上限、他形式の保持を確認する。

- [x] T2: 実セル寸法と現在の配色を kernel に渡し、Web の初回・同列行の pixel 更新を既存 resize 所有で届ける。
      対象: `crates/terminal/src/lib.rs::{Session,EventSink}` の生成・context 適用、`src/{events,live}.rs` と `tests/{native_engine,native_parser,live}.rs` の関連試験。`web/src/components/{TerminalPane,PaneView,WorkspaceSession,AgentTerminalWindow}.vue` の fit/resize、`web/src/resize.ts::ResizeScheduler` と `web/tests/resize.test.ts`、実componentの同grid初回pixel報告を観測する `web/tests/{inline-paint-fixture.ts,inline-paint.spec.ts}` と関連 Web 単体。現行の `crates/server/src/runtime/panes/owner.rs::{geometry_context,Control::Resize}` と既存 `Client::resize` を参照 / 根拠は調査 A4、構造設計「Context と mutex の順序」「Web の測定と世代」
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 既存 owner → context → Term の実寸法と palette、未知値・同値・変更での保留、poison/EOF、初回と同列行変更、重複抑止・再試行・旧世代結果、既存入力と応答を確認する。`owner.rs`のcfg(test)では、Kittyに加えてSixelも無入力のまま期限で保留が消えることを直接観測する（D6）。kernel 側 setter と状態は T1 の範囲を使う。
      点検: taskcheck。ロック順、現行 run/接続と resize 世代、受付済みの制御と失敗伝播を確認する。

- [x] T3: 実 Chafa の固定候補検証をローカル／SSH／WebKitGTK 専用窓と利用手順へつなぐ。
      対象: 新規 Sixel PTY fixture と WebKitGTK の検証スクリプト（参照 `scripts/{machine_kitty_pty,smoke_desktop_agent_kitty}.py`、`scripts/machine_web_fixture.py` の既存 OpenSSH fixtureへの最小 `--sixel` 分岐）、新規 Sixel の Browser spec・Playwright 設定（参照 `web/{playwright.kitty.config.ts,tests/kitty-fixture.ts,tests/terminal-kitty-images.spec.ts,tests/machine-terminal-kitty-images.spec.ts}` の `waitCommit`・`pixel`・`visibleBounds`）、`scripts/smoke` の最初の `case` に置く `--sixel-cli-images` 分岐・使用法、`.aidev/config.yml::smokeCommands`、`docs/{terminal-core,web}.md` の端末画像 / 根拠は調査 F3、設計「異常系と確認方法」、構造設計「tasks への申し送り」
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 上記3表示先の実 CLI 全体、分割 ST・上限と復帰、`CSI 16 t` の正の応答、異なる画素と文字、選択・フォーカス、履歴・再購読・再接続・交代、外部 worktree での起動。Chafa とライブラリは隔離参照から試験 env で渡す。
      点検: cross。変更は試験、検証入口と利用手順のため個別 taskcheck は省く。
