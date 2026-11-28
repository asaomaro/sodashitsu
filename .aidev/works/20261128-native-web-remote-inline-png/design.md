# 仕様 · 選択したSSH先の端末内PNG

## 概要

通常ログインしたWebでSSH先Bを選ぶと、Bの現在の端末購読から来たセル指定PNGを、同じ購読の文字と合わせて描く。接続や表示の所有が変わるまでに確定した同じrunの出力を見返し、再購読で現在のセル表示を復元して入力を続けられる。 [要件](requirements.md) [調査](research.md)

## 設計方針

- BのPTYと端末セルが画像を所有し、Aが既存の通常WS取引を中継する。Vueは受け取った確定と現在の描画先が一致するときに画像を採用する。画像の判定、輸送枠、行順、フォーカスと入力の担当は現在の構成を使う。
- 通常Webのローカル・SSHで既存の `inline_images` を要求する。Bは同じ購読内に `graphics` を載せる。画像を省略した応答も正常な現在の文字端末として扱えるため、Helloの能力追加は不要。画像専用のURL、ストリーム、状態保存、承認画面も不要。
- 描画へ渡す現在確認は既存の `current: () => boolean` と揃える。最初の画像採用は文字描画完了後の現在確認と同じ同期区間で行う。受理済み画像のスクロール・選択・リサイズに伴う再描画に既存のアニメーションフレームを使う。

## 対象範囲

- サーバーは `crates/server/src/runtime/ws.rs` の画像購読判定と、既存bridgeのWS・実Mux試験。Aの通常WS中継、端末パーサー、PNG検査、Bの表示取引とACKの既存上限を使用する。
- Webは `web/src/client.ts`、`web/src/components/{WorkspaceSession,PaneView,TerminalPane,AgentTerminalWindow}.vue` の描画コールバックと `web/src/terminal-images.ts`。`AgentTerminalWindow` は共有描画の呼び出しだけを揃え、画像要求の対象には加えない。既存 `NativeDisplay` のVT組み立てとxtermの文字描画を利用する。
- 配布検証は `scripts/machine_web_fixture.py` に画像用の隔離モードを追加し、`web/tests/machine-workspace.spec.ts` の接続選択と `web/tests/terminal-inline-images.spec.ts` の実PTY・実画素の観測を活用する。利用手順は `docs/web.md`、受入範囲の着地は既存の移行台帳に記録する。

## 依拠する既存の事実

- 一次照合でrootが確認したOSC 1337 `File` では、`inline=1`、セル数のwidth/height、`preserveAspectRatio=0`、BEL/STを使用できる。Rustが既に扱う単一のセル指定PNGはこの範囲に含まれる。Rustの画像上限とセルの挙動は `third_party/vte/src/lib.rs::advance_osc_string`、`third_party/alacritty_terminal/src/term/inline_image.rs`、`crates/terminal/src/{live.rs,render/images.rs}` で確認した。 [iTerm2 Inline Images Protocol](https://iterm2.com/documentation-images.html) [ローカル受入](../20261123-native-iterm-inline-png/test-result.md)
- Bの `bridge/dispatch.rs::admit` は有効な `Role::TerminalClient` と許可されたパスを要求する。`runtime/http.rs::{session,websocket}` はactorの場合にactor側の秘密を使い、現在のleaseを登録する。managed inspect/helperのWSは別経路。通常WSの `PaneSubscribe` はleaseのgrantを取得し、`runtime/panes/hub.rs::Operation::Observe` が対象paneと現在のrunを検査する。画像だけを止めているLinux側の条件は `runtime/ws.rs::PaneSubscribe` にある。
- Bの `runtime/ws.rs::{display,finish_display,send,transmit,changed}` は画像付きcommitに収まらなければ文字commitを使い、現在leaseで送信する。`changed` が接続内のいずれかのACK待ちで次の端末取引を止める。Aの `runtime/machines/proxy/websocket.rs::{websocket,exchange,BrowserAuthority::write}` は現在scopeのWSを開いてテキストを中継し、ブラウザーへの書込みも現在scope/caller/物理接続を確認する。`runtime/bridge/dispatch.rs::OwnedIo` はupgrade後もpermitを保持してactorを検査する。`runtime/ws/publication.rs::Output::attach` の専用Protected処理は通常端末の送信個々にpane/runを付す仕組みではない。端末取引は `runtime/ws.rs::send` のleaseと既存のbridge所有の境界を使う。以下の `runtime/` は `crates/server/src/runtime/`。
- Web `Client` は通常・仮の両購読に既存フラグを送れる。`TerminalModel` は現在のpane/run、連続するsequence、行キーとgraphicsを検査する。`MachineTransport` は物理bindingを保持し、`App.vue` はscope変更で `viewKey` を変え、同じscopeでは再照合してrebindする。`PaneView` はrunをcomponentのkeyにし、`WorkspaceSession.retainedRuns` は一時切断中の同runを表示に残す。根拠は `web/src/{client,protocol,machine-scope}.ts`、`web/src/App.vue::{viewKey,restoreBinding,selectMachine,returnLocal}`、`web/src/components/{WorkspaceSession,PaneView}.vue`。Git機能から継承した能力getterと初回suspend前の採取順は変更を要しない。 [遠隔GitのD10・D11](../20261128-native-web-remote-git-review/decisions.md)
- `TerminalPane.apply` は `NativeDisplay` のxterm書込みを待つ。現在の `TerminalImages` は該当セルを `viewportY` に描き、不要なBlob URLを解放する。画像layerの `pointer-events:none` と `aria-hidden` により、既存の操作面がクリック、選択、スクロール、入力を受ける。rootが確認した固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/term/imageAddon.ts` と `TerminalRegistry.ts:335-365` も通常端末内の表示として扱う。この連続性をフォーカスとキーの根拠とする。 [調査の画面比較](research.md#既存画面と操作の連続性)

## インターフェースとデータ

| 境界 | 送る内容と確認 |
| --- | --- |
| Web → B | 既存 `pane_subscribe` の `pane_id`、`run_id`、任意 `inline_images: true`。省略・falseなら文字購読。Bは直接ログイン、または現在の正規 `TerminalClient` actorによる通常WSで画像を許す。 |
| B → Web | `terminal_begin`、`terminal_rows`、`terminal_commit` の現在のpane/run/sequence。任意 `graphics` は検証済みPNG assetと行キー単位の画像片。既存 `pane_ack` のpane/run/sequenceで応答する。 |
| Web内部 | 描画コールバックの形は `(snapshot: Snapshot, current: () => boolean) => Promise<boolean>`。`current` はその呼び出しで現在の接続・購読・描画先を確認する。`false` はその呼び出しの描画が採用されなかったことを表す。サーバーの型や保存形式に追加しない。 |

- OSC全体64KiB、復号PNG最大48,000バイト、一辺1,024、64,000画素、配置1,024セル、1ペイン8枚は引き継ぐ。Webは既存 `inlineGraphics` の8資産、各Base64最大64,000文字、画像片の合計8×1,024セルの検査を使用する。`TerminalModel.retainedBytes` は現行の行・ヘッダーの論理サイズであり、画像の上限は別途フレームと資産数・セル数で与えられる。
- Bの端末フレーム1MiB、取引16MiB、接続ごとの最大64購読と1取引のACK待ち、送信・ACK各3秒は既存値。Aの下りWSは状態文書用の `STATE_BYTES`（4MiB + 8KiB）を持ち、端末フレームはBの1MiB内。Mux DATA 16KiB、チャネルcredit 64KiBを使う。根拠は `runtime/ws.rs` の定数と購読処理、`runtime/machines/proxy/websocket.rs::exchange`、`crates/domain/src/lib.rs::MAX_DOCUMENT_BYTES`、`crates/machines/src/limits.rs`。

## 振る舞いの詳細

### Bの許可とAの中継

1. 通常の `WorkspaceSession` は機器を選んだ場合も画像をオプトインする。仮購読と通常購読の両方が同じ設定を参照する。現在の対応判定は購読の結果に画像が含まれるかで足りる。
2. Bは認証された直接WSまたは正規 `TerminalClient` の通常WSで、既存のgrantと現在のpane/runの観測が成功した購読にだけ、この要求を記録する。画像フラグが無い購読や別のactor役割には画像を添付しない。Aの選択scope、既存pin/actor/leaseでは認可を追加・拡張する操作は生じない。
3. Bは現在の同じ取引で文字と画像を送る。画像を添えられない場合は残り予算内の文字commitを送る。AはWSのメッセージを現行の有界中継で扱う。送出済みフレームに対する認証の遡及はできないため、A/Bの現在接続による送信制約と、Webの適用直前の現在確認をそれぞれ保つ。

### 描画先の現在確認

1. `Client.open` でWSと対応する物理bindingを捕捉する。`Client.receive` の描画に渡す関数は、そのWS/epoch/binding、現在のentry、pane/run、購読がdraining/failedでないこと、該当描画の既存期限を同じ出力について照合する。ローカルはbindingなし。bindingの比較に受信時に改めて採った最新bindingを起点として使わない。購読を保ったままアクティブペインだけが変わった場合、他の可視分割ペインの描画は有効とする。
2. `receive` の通常描画には現在も可視の購読であること、仮描画には保持した `entry.provisional` と既存 `current`、引継ぎ中の仮描画には保持した `entry.handover` と既存 `current` を組み合わせる。`Client.view` の可視面へ移す引継ぎ描画も同じコールバックを使い、view revision、handoverの同一性と描画時の `entry.model.current` を照合する。引継ぎの所有は有効で、より新しいモデルだけが到着した場合は既存の最新スナップショットで再試行する分岐に戻す。既存の上限時間・試行回数を使う。現在確認を渡す経路でACKや通知確定の順を変えない。期限切れや描画待ちの終了後は同じ関数が失効する。
3. `WorkspaceSession` と仮描画の通知コールバックは、描画呼び出しまでの `nextTick` と、その時点の表示先・通知 `current` を照合し、`PaneView` または仮 `TerminalPane` に渡す。`PaneView` は同じpane/runと同じTerminalPaneであることを追加する。`AgentTerminalWindow` は現在の専用run判定と組み合わせて渡す。受理済み判定を返すときも同一の描画先であることを確認する。
4. `TerminalPane.apply` は `nextTick` と `mountedReady` の後、文字描画を始める直前に確認する。失効が先なら文字や画像の更新を始めない。`NativeDisplay.apply` の完了後、既存のsnapshot同一性とcomponentの存続に加え、渡された `current` を確認する。文字への適用を始めた描画がそこで失効し、今もこのapplyのsnapshotが最新なら旧画像をclearする。文字と旧画像の行順の一致を保証できなくなるため。新しいapplyがすでに始まった場合は、旧applyから新しい画像や表示をclearしない。文字と画像が揃っていた既受理の同run表示は、まだ文字描画を始めていない失効で消さず、同scopeの読み取り専用表示として扱う。
5. 有効な描画は確認直後に画像スナップショットを同期で採用し、既存 `TerminalImages.paint` を使って最初のDOM更新を行う。画像無しならこの時点でclearする。端末の寸法・バッファ・初期レイアウトが揃わない時は現行の判定に従い、既存のresize/renderで現在の受理済み画像を描ける。xtermの文字確定以外に初回画像用のタイマー、待機rAF、ACK待ちを追加しない。授受のための一時 `current` は採用まで使い、採用後に通知handoverが終わっても画像を保持できる。
6. `TerminalImages` は新しい受理時とclear時に古い予定フレームを取り消す。通常のscroll・selection・render・resizeから来るrAFは、その実行直前に同じ受理済みsnapshotで、componentが存続し `NativeDisplay.paintedSnapshot()` がそのsnapshotであるときだけ描く。保留中の受信画像をrAFに載せない。画像無し、asset置換・消去、scope/component終了で対象を失ったBlob URLを解放する。既存の `visibility`、フォーカス、カーソル、キーの送信先の判定を使うため、画像到着自体がフォーカスや入力を変更することはない。

### 接続交代と既存操作

- 同じscopeで物理接続が再確立したら旧WSの未採用画像を捨て、新しい購読の初回取引を採用する。同じrunの現在の通常・代替・履歴をBのスナップショットから再構成する。AとBで同じUUIDでもscopeが別なら旧画像・参照を再利用しない。paneを離れる、表示を閉じる、runが変わる場合は既存の表示キー・unmountで切り替える。
- 履歴上の画像は同じ行キーを追い、内容が上書き・消去されたセルから除く。通常端末の履歴キー、スクロールバー、ポインター操作と選択をそのまま使う。既存のキーで履歴を見返した後、ライブ位置へ戻ってBの有効なrunへ入力できる。画像表示に承認や新しいUI操作は加えない。

## ドメイン固有の考慮

- 既存UUIDと現在のrunを使い、同じ文字列のUUIDで異なるscopeを同一視しない。現在のactor認証を置換する資格情報は導入しない。画像データはBの有効なPTY出力に由来し、外部URL、画像ファイル、実行コマンドやユーザーの実stateを扱う経路を持たない。CSPと生成したBlob URLの扱いは既存Webと共通。 [リポジトリ規約](../../../AGENTS.md)
- 実装のまとまりはサーバー購読＋既存A/Muxの検証、Webの購読＋描画所有、配布実SSHの利用確認＋文書の3件を想定する。前二つは権限・所有を独立点検し、同じRust差分のサーバー試験は同じ固定release buildにまとめる。新しい依存方向・データ形式・モジュール所有者は生じず、上記の実装アンカーで作業に分解できるため、別のarchitecture工程は省略候補とする。 [調査の実装アンカー](research.md#影響範囲と実装アンカー)

## エラーと取消

| 状況 | 振る舞い |
| --- | --- |
| 不正PNG、非対応指定、第9画像 | Bの既存パーサーが画像を確定せず、後続の文字と入力を受ける。有効な既存セルは同じ規則で維持する。 |
| 画像付きcommitが残り予算に入らない、画像を返さないWS | Bは文字のcommitを維持する。表示側はそのcommitの画像をclearし、引き続き文字を表示してACKと通常入力を続ける。 |
| 購読取消、接続失効、run・描画先の交代 | 既存の取消と、受信・描画それぞれの現在確認に従う。失効後の保留画像を採用せず、失効した描画を正常な描画としてACKしない。既存の仮描画取消用ACKは現在のWSで取引を精算する限り維持する。 |
| ACK省略、中継切断、Bの停止 | 既存期限・actor取消・WS/Mux終了が輸送枠と観測を回収する。入力は既存状態に従い停止し、有効な接続で再開する。Bが停止している間の入力成功は要求しない。 |

## 試験と配布確認

- **Rustと実Mux。** `bridge/service_tests.rs` の現行 `Fixture::connection`、`Connection::open_websocket`、realm close試験から、実PTYと現在の `TerminalClient` で画像付きcommit、同runの文字のみ購読、違うrunの拒否、ACK後の次の表示・入力、非応答と切断後のpermit回復を確認する。別の通常端末が同じ生きたリンクで使えることを観測する。既存 `finish_display` の文字縮退試験を関連範囲に含める。実Muxまたは配布実SSHの一方で、PNGの画像データを持つ上限内の複数画像をPTyから出し、実際の画像付きcommitが64KiB超かつ1MiB以内であったと受信フレームのバイト長から確認する。PNGの余分なメタデータを増やしてもBが除くため、境界確認の入力には実画像データを使う。
- **描画失効。** `web/tests/client.test.ts` の制御可能な描画と、Vueの描画を観測できる試験を使い、通常・仮・引継ぎの現在確認、開始前とxterm描画待ち中の失効、同じcomponentの新しいapplyから旧applyを分離すること、予定rAFを処理しても旧画像が現れないことを確認する。画像無しcommit・置換・unmountでBlob URLが解放されることを観測する。Bの画像購読は今回の機能範囲の追加なので、同じ実Mux正対照のbinaryでフラグ無し/falseの文字応答と、フラグありの画像応答を比較する。B実装の不具合を修正した場合は、その修正前条件だけを戻した配布物またはserverテストbinaryで回帰の負対照を行う。保留画像の回帰試験の負対照は、テストが狙う最終の現在確認・旧applyのclear範囲・予定描画確認の欠落だけを再現する。同じ修正済み成果物と照合し、対象差分を戻した試験の失敗は生ログを残す。 [負対照規約](../../conventions/regression-negative-control.md)
- **配布とOpenSSH。** 隔離した通常ログインのA/Bに同一workspace/pane UUIDと異なる画像・識別文字を設定する。画像モードはPythonの通常fixtureにGit不要で加え、既存通常モードとGitモードの終了検査を保つ。画像モードに無関係なreceipt編集を要求しない。Bの描画はBの実PTY、AはAのfixture端末から出す。ブラウザーで機器を切り替え、文字、タイルのセル位置と実RGBA画素、フォーカス、入力先を観測する。通常・代替と復帰、上書き・消去、履歴スクロール、同run再購読、`disconnect` での同じBの実SSH復旧、停止・起動での新run、上限拒否後の文字とキー入力を確認する。画素・履歴・入力成功はブラウザー側で判断し、テスト補助のWSは前提の作成とサーバー状態の確認に使う。 [E2E観測規約](../../conventions/e2e-observe-browser.md)
- **起動確認。** 関連サーバー試験、Vue型・単体テスト、ローカル画像E2Eと既存SSH端末E2Eの後、固定配布コミットを隔離worktreeで起動し、配信したVueとChromiumの画像・文字・入力を確認する。B停止/再起動の失効と、同じB/同runを継続する物理接続の交代を個別に記録する。利用条件と限界を文書へ反映し、独立最終レビューを行う。

## 受け入れ基準との対応

- AC1: Python fixtureが同じUUIDを持つA/Bの実PTYへ異なるPNGと識別文字を用意する。通常ログインからBを選んだブラウザーの正規WS、文字、該当セルのスクリーンショットでBの結果を照合する。
- AC2: BのPTY fixtureに画面の上書き・消去、通常/代替切替、履歴生成コマンドを入力する。ペイン・機器・runの切替は通常UIを使い、`disconnect` は実OpenSSHを再接続する。ブラウザーが同runでは残る画素を復元し、別pane/scope/runでは旧画素を描かないことを確認する。
- AC3: bridge試験が現在のactor、誤ったrun、ACK省略、realm close、B停止を入力する。Webの遅延描画試験と実SSH切断から保留結果を与え、旧描画の不採用、Blobと輸送枠の回収、新しい正規端末の入力を確認する。
- AC4: PTY fixtureが不正PNG、第9画像などの上限外入力を出し、`finish_display` の境界試験が残り予算不足を作る。画像を返さない現在のWSの文字commitもVueへ与える。新しい文字、実入力、画像の回収、画像のための外部リクエストの不在を確認する。
- AC5: 固定配布物の通常ログイン、隔離OpenSSHとPTY、Chromiumを使用する。スクリーンショット、ブラウザーのフレーム、既存ローカル画像・通常SSH端末の結果、隔離worktreeでの起動記録、利用手順と独立最終レビューを揃える。
- AC-I1: fixtureに画像のあるBと別の端末を用意し、利用者相当の通常picker・タブ・終了操作で選択する。それぞれの端末が現在の出力だけを表示することをブラウザーで確認する。
- AC-I2: ブラウザー側の現在のpane/runへ正規確定を送り、遅延描画試験と実物の切断でその所有を失効させる。現在の確定だけで画像が現れ、失効後の画像や別承認画面が現れないことを観測する。
- AC-I3: Playwrightから通常端末の既存履歴キーを押し、ライブ位置へ戻ってBのPTY fixtureへ入力する。ブラウザーの送信フレームとPTYの識別付き新規文字から入力が1回、同runに届いたことを確認する。
- AC-I4: 端末外の操作部品と端末にPlaywrightで焦点を置き、その場でBのPTYが画像を出す条件を作る。画像の到着・復元で `activeElement` が勝手に動かないことを画素と併せて確認する。機器選択・入力復帰に既存のフォーカス挙動がある場合はその終了後に観測する。
- AC-I5: Bの画像タイル上でPlaywrightのポインター、選択、ホイール・スクロールを使う。画像と文字が同じ行にあり、通常選択と同runへの入力・出力が続くことを画面とフレームで確認する。
