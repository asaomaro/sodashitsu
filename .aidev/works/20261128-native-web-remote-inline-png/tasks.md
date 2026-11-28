# タスク · 選択したSSH先の端末内PNG

## 実装方針

BのPTYで確定した画像を既存の端末購読に含め、通常のSSH中継とVueのセル描画で扱う。利用者が選択した端末で画像と履歴を読み、同じ実行への入力を続けるまでを一つのworkで受け入れる。差分はサーバー、Web、配布検証と文書の3件にまとめる。利用の完了が両実装と配布検証に依存し、個別に受け入れる操作がないためsubtask化しない。 [設計](design.md) [調査](research.md)

## 作業順序と依存関係

下の `依存:` に従う。サーバーとWebは既存の同じwire契約を使い、変更対象がRustとVueに分かれる。対象が重ならず共有のrelease buildをWeb側から実行しない範囲では、サーバーとWebの編集・対象試験を並行できる。共有ファイルや共通buildに変更が及ぶ場合は直列に戻す。T2の個別Web試験で既存サーバーとの接続を使う場合も、配布候補での実SSH観測を先取りした扱いにしない。

## リスクと留意点

- 能力広告とwireの追加は不要。既存の `inline_images` と省略可能な `graphics`、1MiB/16MiBの予算、現在のactor/lease、1接続1取引のACK待ちを使う。Aの中継枠をまたぐ試験は、メタデータを除去した後の画像付きcommitのバイト数を観測する。 [調査の上限と所有](research.md#取引の限界接続の所有と広告)
- 描画の現在確認は通常・仮・引継ぎから、文字描画の前後と画像採用まで届ける。旧applyが作成した文字と旧画像の一致を保証できないときは、そのapplyが最新の場合だけ画像をclearする。確定済みの同runの読み取り専用表示は接続待ちで使える。ウィンドウの選択、フォーカス、キー送信は既存端末の処理に従う。 [描画先の設計](design.md#描画先の現在確認)
- 実行、接続、資格情報、状態は隔離fixtureを使う。製品不具合が配布検証で見つかった場合は対応する実装タスクに戻し、関連試験、回帰試験の負対照と同差分の独立点検を行って候補を固定し直す。 [リポジトリ規約](../../../AGENTS.md) [負対照規約](../../conventions/regression-negative-control.md)

## テスト方針

- Rustは同じ担当が既存release targetを使う。T1の対象ソースとテストが完成した時点で固定し、`cargo fmt -- --check` と `cargo test --release --locked` の既存releaseプロファイルを使う。T1の新規ケースと関連する画像縮退、実actor・lease・ACKの確認は同じserverテストbinaryから選んで実行する。フラグ変更前の文字応答は省略購読の現行試験と旧条件の照合で確認できる。全serverまたはパーサー全体を重複実行する必要はない。
- T2は対象Web単体・SFC/描画の回帰確認に絞る。修正前コードで回帰試験が失敗することを確認し、失敗時の生ログと復元後の `cmp` を記録する。配布assetを使うテストで製品の負対照が必要なときは、対象の製品差分だけを戻した候補をビルドして試す。関連する保護を個別に識別できる範囲で試験をまとめ、成立した正対照を保持する。 [負対照規約](../../conventions/regression-negative-control.md)
- T3の結合用候補はWeb全体unitと配布用Web buildを一回行い、同じアセットをreleaseサーバーに埋め込む。候補のソースcommit・assets・binaryの対応を記録し、実SSHとローカル画像・通常SSH端末の関連回帰を実行する。ブラウザーが描いた画素と文字、ブラウザーの送受信・フォーカス・入力を合否の根拠にする。 [E2E観測規約](../../conventions/e2e-observe-browser.md)
- T1とT2は独立した `taskcheck`。T3はテストと文書に限るため全体の `cross` に含める。T3の検証と `cross` を終えてローカルコミットし、test工程では作業外の別worktreeに固定コミットをチェックアウトして `aidev smoke` の対象コマンドを実行する。固定候補で成立した単体結果を引き継ぎ、起動・実SSHの結果を `test-result.md` に記録する。最後に実装から独立したコンテキストで全差分をレビューする。

## タスク

- [x] T1: Bの通常端末購読で画像をオプトインできるようにし、既存の実Muxで有界な表示と回収を確認する。
      対象: `crates/server/src/runtime/ws.rs::{Subscribe,Method::PaneSubscribe,display,finish_display,transmit,changed}`、`crates/server/src/runtime/bridge/service_tests.rs::{Fixture::connection,Connection::open_websocket,actual_remote_ws_lease_fences_resize_and_returns_upgraded_io_permits_on_realm_close}` と実画像用の関連ケース。参照は `runtime/http.rs::{session,websocket}`、`runtime/panes/hub.rs::Operation::Observe`、`runtime/bridge/dispatch.rs::{admit,OwnedIo}`、`runtime/machines/proxy/websocket.rs::{websocket,exchange,BrowserAuthority::write}`、`crates/machines/src/limits.rs` / 根拠は research「PNG形式とBの端末購読」「取引の限界、接続の所有と広告」と実装アンカーの1・2行目
      依存: なし
      AC: AC1, AC2, AC3, AC4
      検証: 実PTYのPNGと文字を、現在の `TerminalClient` で画像付き、フラグ無しで文字のみのcommitとして実Muxから受ける。現在のpane/run、誤ったrun・失効actorと他roleの拒否、正しいACK後の次の表示と入力、ACK省略・realm close後の回収を確認する。Bプロセスの停止・再起動は、fixtureを消費して終了するこのunitと区別し、T3の実SSHで観測する。生きたリンクに残る別の通常端末が使えることを観測する。既存 `inline_png_commit_preserves_text_at_frame_and_transaction_limits` を同じbinaryで実行し、画像がフレームまたは取引の予算に収まらなくても文字が確定することを確認する。実PNGの画像付きcommitが64KiB creditを超え、1MiB以内で完全に届いた証拠を本タスクまたは配布実SSHの検証に残す。
      点検: taskcheck。actor・lease・pane/run、現行購読でのオプトイン、送信枠とACK、切断時の観測・チャネル回収。

- [x] T2: Webの通常SSH購読で画像を求め、現在の描画でのみ画像を採用する。
      対象: `web/src/client.ts::{Hooks,open,receive,prepareNotification,view,reconcile}`、`web/src/components/WorkspaceSession.vue` の `render` と `openNotificationTarget`、`PaneView.vue::apply`、`TerminalPane.vue::apply`、`AgentTerminalWindow.vue` の `render`、`web/src/terminal-images.ts::{update,clear,refresh,paint}`、`web/tests/{client,terminal,protocol}.test.ts` と対応するVue描画の回帰試験。配布検証で判明した履歴減少の行対応は `web/src/terminal.ts::NativeDisplay::paint` と実xterm回帰も含む（D6）。参照は `web/src/machine-scope.ts::MachineTransport`、`web/src/terminal.ts::NativeDisplay::paintedSnapshot`、`web/src/protocol.ts::TerminalModel` / 根拠は research「既存画面と操作の連続性」と実装アンカーの3行目、design「描画先の現在確認」
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 通常と仮購読のオプトイン、通常・仮・引継ぎの描画と可視面への引継ぎ再描画で、旧binding・entry・run・期限・表示先を拒否する。描画開始前の失効で既受理画像を保持し、文字描画待ち中の失効では最新applyの場合だけ旧画像をclearすること、新applyは旧clearの影響を受けないことを確認する。初回同期採用後に既存rAFが同じ受理済み画像を扱い、破棄済みcomponentへ描かないこと、画像無し・asset置換・unmountでBlobが解放されることを回帰試験で確認する。画像無しで既存の描画・入力・ACKと仮描画の精算が続くことも確認する。
      点検: taskcheck。3描画経路の現在確認、引継ぎと期限、awaitの前後、rAFとBlob寿命、既存表示・入力の継続。

- [x] T3: 固定配布Webで実SSH先の画像を読み、履歴から同じ端末に戻れることを確認して再検証入口を残す。
      対象: `scripts/machine_web_fixture.py::{main,RestartablePeer}`、`scripts/smoke_machine_ssh.py`、新規 `web/tests/machine-terminal-inline-images.spec.ts`、`web/tests/{machine-workspace,terminal-inline-images}.spec.ts` の通常ログイン・picker・PTYと `pixel`、`web/playwright.machine.config.ts::testMatch`、`scripts/smoke` の `--web-remote-git` に沿う画像用入口、`.aidev/config.yml::smokeCommands`、`docs/web.md` の端末利用手順 / 根拠は research「実現性と検証時の注意」と実装アンカーの4行目、design「試験と配布確認」
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: Gitを使わない画像fixtureモードでA/Bの同一UUIDに異なるPNGと識別文字を用意する。現行の通常・Gitモードの終了検査を保ち、画像モードはreceipt編集なしで終了する。ChromiumでBの画素とセル位置、文字とACK、上書き・消去・通常/代替・履歴、端末上の選択とフォーカス、履歴から戻った同じrunへの実入力を観測する。同runの再購読と実SSH物理再接続を成立させ、別pane/scope/runでは旧画像を描かない。不正/上限超過時の文字と入力、画像用外部要求がないことを確認する。Bプロセスの停止・再起動も、同じBを生かすSSH物理再接続とは別に観測する。ローカルPNG E2Eと既存SSH端末の回帰、配布候補と同じ条件で起動できる恒久スモーク入口を整え、利用条件と境界を文書化する。固定コミットでの作業外起動と独立最終レビューは後続の共通工程で行う。
      点検: cross。配布物とソースの一致、実PTY/OpenSSH/Chromiumでの一連操作、各レイヤーの取消・解放の観測、利用文書とスモーク入口。
