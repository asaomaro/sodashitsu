# タスク · 実Chafaの画像を端末で読み、作業を続ける

## 実装方針

実PTYのKitty出力を現在runの端末モデルで受け、同じセル画像を通常ローカルWeb・選択SSH先Web・固定run専用窓へ届ける。端末処理、専用窓への接続、配布検証を3タスクにまとめる。単独でこの利用操作を受け入れられる差分は無いため、subtask化せず一つのworkで着地する。 [仕様](design.md) [構造設計](architecture.md) [調査](research.md)

## 作業順序と依存関係

下の `依存:` に従う。Rustと専用窓は既存の画像wireで接続され、Rust側の対象とVue・既存窓試験の対象が重ならない。Web側で共有Cargo targetを使わない範囲で実装と局所試験を並行できる。既存 `smoke_desktop_agent_webview.py` の厳密な購読paramsはT2の担当。T3はその入口を再利用し、新しい実画素確認は独立したスクリプトへ置く。

## リスクと留意点

- 画像用期限は同じownerの待機に加える。既存の `next_deadline` と `flush_expired` を同期描画・観測の意味で保つ。普通の文字や既存iTerm2 PNGだけの端末には画像用期限やポーリングを加えない。期限後の未終端APCの残余はVTの終端・中止で再同期するまで表示しない。 [状態と期限の設計](architecture.md#処理と状態の遷移)
- 完成画像の枠、保留の上限、符号化出力はそれぞれの予算で確認する。画像入力の拒否は通常PTYのエラーやPTY応答にせず、文字とキーを継続する。既知のpoisonはEOFの回収と区別し、`finish_input` の戻り値で `query_capacity` 等の既存エラーを置き換えない。 [仕様の資源境界](design.md#資源の境界)
- 固定された実Chafaを隔離したテスト用のパスとライブラリ環境で実行し、製品依存には加えない。期待する画像画素は、同じ実CLI条件で採取したrawの内部サンプルやalpha合成値を使う。既存の実server・実state・資格情報には触れない。 [実出力と画素の調査](research.md#判明した事実) [PJ規約](../../../AGENTS.md)

## テスト方針

- T1は対象ソースと試験を完成させてから候補を固定する。Cargoは一担当に集約し、既存release target・`--release --locked` で関連の実行ファイルをできるだけ一度の `--no-run` にまとめる。報告された正対照テストbinaryを保存し、条件別の実行や再確認に使う。独立manifestのVTE `no_std`/ANSI確認が必要な場合も固定依存と隔離作業領域で実行し、vendorの作業ツリーやtargetを増やさない。全serverの重複実行はしない。整形は `cargo fmt -- --check` を使い、対象vendorは必要な箇所を個別に確認する。
- T2は専用窓と既存契約の局所Web検証。T3でWeb全体unitと配布Web buildを結合候補ごとに一度実行し、同じassetを埋め込んだreleaseサーバーとrelease専用窓を候補にする。ソースcommit・配信asset・binaryの対応を記録して、実Chafa/OpenSSH/Chromium/GTKの検証から参照する。
- 現行製品がKitty APCを無視するのは今回追加する機能の前提。これを理由に全Rustの旧版負対照buildを要求しない。実装中に既存動作の不具合を是正した場合は、修正箇所を戻した製品差分で対象の回帰試験が落ちることを確認し、失敗の生ログ、復元時の `cmp`、正対照を保存する。使う成果物に修正差分を戻したソースが含まれることを確認する。 [回帰試験規約](../../conventions/regression-negative-control.md)
- T1/T2は所有の独立 `taskcheck`。T3の配布試験・手順はタスク全体の `cross` で確認する。製品修正が見つかった場合は該当タスクへ戻して対象差分を再検証・独立点検する。T3のコミット後、test工程で作業外の別worktreeから固定起動・対象スモークを実行して結果を記録する。その後に全差分のfresh finalを別コンテキストで行い、修正差分は再レビューする。 [E2E観測規約](../../conventions/e2e-observe-browser.md)

## タスク

- [x] T1: 現在runの端末で分割Kitty画像を有界に受け、既存PNGセルに採用して保留を回収する。
      対象: `third_party/vte/src/lib.rs::{Parser,Perform,PendingString,advance_esc,change_state}`、`third_party/vte/src/ansi.rs::{Handler,Processor,Performer::execute}`、`third_party/alacritty_terminal/src/term/{mod,inline_image}.rs` の `Term::inline_image/reset_state/move_forward` と `InlineImages`、既存 `third_party/alacritty_terminal/src/term/cell/storage.rs::tests::extra` のfixture初期化、 新規 `third_party/alacritty_terminal/src/term/kitty_graphics.rs` の `KittyGraphics/KittyApc/KittyTransfer`、`crates/terminal/src/live.rs::{feed,finish_input,next_deadline,flush_expired}` と `crates/terminal/tests/{live,native_engine,response_role}.rs`、`crates/server/src/runtime/panes/owner.rs::run` と関連試験。既存画像wireの参照・検証は `crates/terminal/src/render/images.rs::RenderSnapshot::graphics`、`crates/server/src/runtime/ws.rs::inline_png_commit_preserves_text_at_frame_and_transaction_limits`、`runtime/bridge/service_tests/inline_png.rs` の実MuxとACK試験 / 根拠は research実装アンカー1・2行目、architecture「構成と責務」「処理と状態の遷移」
      依存: なし
      AC: AC1, AC2, AC3, AC-I2, AC-I3
      検証: VTEの `no_std`/ANSIで既存VT・同期更新・OSC 1337とG以外のAPC/SOS/PMを確認する。実採取に沿う本文無し開始・独立Base64・本文無し完了、STの分割、厳密な寸法・長さ・コマンド上限、拒否と回復、共有8資産と符号化上限を確認する。CAN/SUBはG内とG間の両方、別ESC・reset・期限をまたぐ開いた新開始・EOFの取消では、後続文字と次の有効なAPCが届き、以前の保留が残らないことを確認する。明示c/rの画像位置、複数行と右端・下端のカーソル、既存iTerm2のカーソル、履歴/代替/消去、PNGの画素とalphaを比較する。ownerでは実PTYの無出力時も期限で回収し、通常端末は画像用期限無し、未完画像は同期描画・query・入力readyを妨げないことを観測する。EOF呼出前にpoisonを記録し、healthyな同期保留の反映、poison時にも未完状態を回収すること、既知の `query_capacity` 等が `terminal_resource_limit` で上書きされないことを確認する。現行の画像付きcommitの予算と実Mux/ACK・文字縮退・通常入力は関連Rust試験を同じ固定候補から実行する。
      点検: taskcheck。標準VTとの順序、寸法と資源、期限・EOF・poisonと既存同期の分離、画像資産とセルの所有。

- [x] T2: 既存の固定run専用窓が、現在の端末から画像付き確定を受けられるようにする。
      対象: `web/src/components/AgentTerminalWindow.vue` の `Client` オプションと `current/render`、`web/tests/client.test.ts` の固定runと画像購読の関連ケース、`scripts/smoke_desktop_agent_webview.py::{current_run,run_changed_before_subscribe}` の購読params照合。参照は `web/src/{client,desktop-agent-target,protocol,terminal-images}.ts` の `pane_subscribe/desktopAgentPane/TerminalModel/TerminalImages`、`TerminalPane.vue::apply`、`WorkspaceSession.vue` の既存オプトイン、`crates/desktop-assistant/src/webview_main.rs` の専用ルート / 根拠は research実装アンカー2行目、architectureの投影とWeb
      依存: なし
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I4, AC-I5
      検証: 専用窓で認証後の明示workspace/pane/runだけを `inline_images: true` で購読し、旧run・誤った所属・失効後に購読や入力を誤らないことを確認する。現在runの終了まで既存テキスト・入力・描画所有を保つ。既存の `graphics` 有無、通常Web/SSH購読、キャンセル後の画像採用とBlob回収、フォーカスを動かさない既存経路を局所Web試験で確認する。固定runの厳密な実窓検査は画像フラグを明示して維持し、同じ配布バイナリーでT3と合わせて実行する。
      点検: taskcheck。固定run・認証・画像オプトイン、共有描画の現在性と専用窓回帰。

- [x] T3: 固定配布物で実Chafaの画像を読み、履歴から同じ端末に戻れることを実機で確認する。
      対象: 新規 `scripts/machine_kitty_pty.py` の実Chafa起動・採取・操作、`scripts/machine_web_fixture.py::{main,RestartablePeer}`、`scripts/smoke_machine_ssh.py`、新規 `web/tests/kitty-fixture.ts` の共通fixture/画素・所有観測、`web/tests/terminal-kitty-images.spec.ts` と `web/tests/machine-terminal-kitty-images.spec.ts`、新規 `web/playwright.kitty.config.ts::testMatch`（Chafa必須の専用入口）、専用窓の新規 `scripts/smoke_desktop_agent_kitty.py` とX11画素取得の起点 `scripts/smoke_desktop_screenshot.py::capture`、`scripts/smoke` の画像/専用窓入口に沿う恒久スモーク、`.aidev/config.yml::smokeCommands`、`docs/web.md`。参照と既存回帰に `web/tests/{terminal-inline-images,machine-terminal-inline-images,machine-workspace}.spec.ts` と `scripts/smoke_desktop_agent_webview.py` / 根拠は research実装アンカー3行目、designの配布検証
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 固定Chafa packagesを照合し、同じUUIDの隔離ローカル/SSH先に別の元画像と文字を用意する。通常起動した実CLIのPTY winsize、raw画素の期待、配布ChromiumとX11 WebKitGTKの実画素を対応づける。画像と文字、履歴・上書き/消去、同run再購読、機器/ペイン/窓/run交代、再接続、画像上の選択・スクロールとフォーカス、同runへ1回送った次のコマンドと新しい文字を観測する。実CLIの受入を人工APCやACKで代替しない。既存iTerm2・SSH端末・固定run WebViewの関連回帰と合わせ、利用条件、対応命令、上限、未検証範囲、恒久起動入口を記録する。
      点検: cross。配布候補と証跡の一致、実PTY/OpenSSH/Chromium・WebKitの画素と操作、継続・資源回収、文書とスモーク。
