# T3 採用端末の画像貼り付けとファイルドロップ

採用 Vue の端末と操作を維持し、画像・ファイル転送は現行 `Client` の入力キューに結ぶ。固定 TypeScript HEAD `176b20258b2082fa92b70abebc07e08e3023caef` と Rust 現行の画面・クライアントを照合した。

## 接続点

| 入口 | 採用 Vue の既存処理 | 現行への結線 |
|---|---|---|
| 画像のキー、追加キー | `KeyInputController::{resolveTerminalKey,inject,pasteImage}` が割当・端末フォーカスを判定し、直接割当の fallback バイトを `ImagePastePort.fromKey` に渡す。prefix 内の割当には通常キーの fallback がない。`KeyRouter` は長押しから同じ処理を再起動しない。 | 採用の判定を維持し、キー処理中に `Client.inputClipboardImage` を呼ぶ。`read` に既存の権限可否と画像読み取りを渡し、読めない・画像なし・2秒で決まらないときは同じキュー位置から fallback を一度送る。 |
| ブラウザの貼り付け | `TerminalRegistry` の capture はテキストを xterm に渡し、画像だけを `onImagePaste` に渡す。画像のとき既定を止めるので空の paste が混ざらない。 | 既存 `pasteBlob` 相当の口で同じ `Client` に渡す。`Ctrl+Shift+V` とメニューは既存 `readClipboardForPaste` でテキスト優先。テキストは現行の通常入力、画像だけの判明時点で同じ転送キューへ入れる。非同期の読み戻り時も元の run・接続・画面所有を照合する。 |
| ドロップ | `useTerminalSurface::{canDrop,onDrop}` を基本画面と `GraphTerminalWindow` が共用する。`readDropPayload` はイベント中に File/URI/文字を同期取得する。drag depth による枠、pane の選択、pane 外で OS ファイルを落とした場合のブラウザ遷移防止は採用処理にある。 | `FileTransfer.drop` 相当の狭い口から、File と file URI を `Client.inputDroppedFile` に渡す。ファイル無しの文字ドロップは既存どおり ESC を落として通常 paste。ネイティブの MIME・件数・合計サイズ・ローカルパス照合を共有する。 |

`native-main.ts` の `new ImagePaster`／`new FileTransfer` の旧サービス依存を、上の口を満たす candidate の薄いアダプターに差し替える。`FileTransferKey`／`useTerminalSurface` は具象クラスから必要な `drop` メソッドの構造型へ絞る。`ImagePaster.ts` と `FileTransfer.ts` の `pane.image.*`／`file.upload.*` アップロードや `onOpened` の旧 `file.info` は採用の current 経路から外す。再構成 `PaneView` は端末へのイベント転送、`TerminalPane.vue` は clipboard/drop の取得と scope、`WorkspaceSession.vue` は対象選択を担う。そこから入力処理だけを共有する。

## 入力順と所有

- 画像キー・ブラウザ画像 paste・ファイル drop の仕事は `Client.inputClipboardImage`／`inputDroppedFile` の一件で表す。`Client.pump` が場所の確定、bracketed paste、パス入力、通常キーの順序を持つ。元クラスの20秒の `InputGate.holdInput` と転送キュー、`hold.cancel(pasteBytes(path))` をこの経路で実行しない。構造変更の `InputGate` は維持し、既存保持の判定を共有して副作用を起こす前に転送の受付可否を決める。native 転送を新規 pane へ振り替えない。アップロード結果のパスは一度だけ送る。
- 採用 `KeyInputController` のキー判定、IME/AltGr、`preventDefault`、prefix と直接割当の違い、通常入力欄の paste、元の `keyup` を維持する。再構成 `TerminalPane.vue` が Kitty 入力に使う `beginClipboardKey`／`clipboardKeyPress` を第2キーリスナーとして重ねない。候補が明示的に Kitty の repeat/release を送る箇所に限り、既存の `onFallback` と `press.acceptsFallback/acceptsRelease` を `Client.input` の guard として共有する。画像扱いにした同じ押下の release だけ、切替後の別 pane へ漏らさない。Desktop WebView の `soda-native-clipboard-start` も現行 `readNativeClipboardImage` を共有できる。選択中の端末が native 転送を同期受理した場合だけイベントを奪う。
- アダプターは起点の client、機器・接続 epoch、pane UUID、run UUID、画面の選択 revision と実際の端末の要素を固定する。`NativeComposition` の成功した paint と `Client` の painted/run 判定、`Snapshot.header.input` から貼る時点のモードを得る。focusout、modal による入力停止、pane/run 変更、ホスト切替、reconnect、unmount では既存の scope を abort する。終端 `pump` でも同じ owner と scope を維持し、過去の clipboard 読み結果やアップロード応答でフォーカスを戻さない。`Client` の転送失敗・取消の通知は `NativeComposition` から既存 toast に接続する。
- **別の可視 pane への drop** は `view.focusPane` の呼出しだけでは `Client.active` が移らない。既存 `ViewSync.refresh`→`client.view` で同期の active 切替と paint を確認し、`WorkspaceSession.droppedFile` と同じ `DroppedFileInput.selected` の確定を使う。target の run と表示をドラッグ時に固定し、選択後に `modes` を使う前に実際の DOM フォーカスを照合する。既に描画済みなら active 切替直後に FIFO を確保する。追加 paint が必要なら同一操作の選択・paint を待つ間だけ受理を保留し、別操作がフォーカスを取ったら破棄する。貼り付け先・server capability を見つけられない機器／グラフ窓では転送を開始しない。
- ドロップの `fileLocality` は既存のブラウザ設定を渡す。ローカルの URI 照合は `Client.prepareFile`→`terminalFiles.info/resolve` が元の URI と File のメタデータをサーバで比較する。パスだけの未照合入力は行わず、元ファイルが渡された場合だけ現行アップロードで扱う。現行の最大8件・合計256 MiB、画像16 MiB、転送一件、フォルダの転送拒否、期限・取消・部分保存の扱いを維持する。

## 端末内のファイルリンクと確認範囲

- 端末文字列の Ctrl/Cmd+クリックと OSC 8 `file:` はドロップと別の T3 導線。既存 `MouseBridge` とリンクの活性化を残し、現行の `TerminalFilePort` の `resolve`→`prepare`→`open` または `downloadUrl/status` を使う。候補・解決の revision と元の paint/run/接続を関連付け、元の URI を検証に渡す。操作を引き渡したこととダウンロード完了を区別し、取り消せる準備は `cancel` する。既存のファイル操作から制御を共用する。T5 の `WorkspaceView` ファイルツリー・編集・Git はそれぞれ既存の専用 API に接続する。
- 基本画面の同一 run から限定検証を進める。機器切替は `Client` の binding/capability が実行対象を固定できる範囲、グラフ窓は現行の購読・選択所有の接続後に確認する。採用グラフ窓の `pane.attach` 等の接続、SSH 先の実機転送、端末リンク、OS クリップボードは単体の画像保存とは個別に確認する。
- 関連試験に元 `ImagePaster`／`FileTransfer`／`KeyInputController`／`TerminalRegistry`、現行 `web/tests/{terminal-clipboard,terminal-dropped-file,terminal-file-links,machine-file-transfer}.spec.ts` と `client.test.ts` の転送ケースを使う。採用画面の実ブラウザで、画像だけの paste→現行 upload 一回→同じ run へのパス一回→後続キー、画像なし fallback と長押し/keyup、テキスト優先、実ファイルの drop と別可視 pane 選択、URI の一致/不一致、選択変更・切断後にパスやキーが流れないことを観測する。受理済み保存が残っても未送信パスの再送はしない。

## 設定ショートカットの後に消える IME 確定

隔離 Chromium の `web-design-parity-file-input-browser-v5.log` は、Ctrl+B → s の `keydown` を xterm の textarea、`keyup` を設定の `BUTTON.settings-switch` が受けたと記録している。設定を閉じると元の textarea は入力可能かつフォーカス済みだが、CDP のかな合成・確定の後に PTY が受け取ったのは Enter の `\r` のみ。同じ CDP 手順で設定ショートカットを挟まない既存 mobile typing は `かな\r` と実 PTY エコーを確認済み。

- **共通経路**。固定 TS、採用 Vue とも `@xterm/xterm@6.0.0`。採用 `KeyInputController.ts:140–142,240–281,298–311` は xterm の custom key handler から `KeyRouter.handle` を呼び、`action.run` と `preventDefault` を keydown で行う。ルーターは keyup と IME 中を素通しする。`ActionDispatcher.ts:239` が設定コンテキストを即時に開き、`SettingsDialog.vue:146–161` は Vue の nextTick で `showModal()` と初期フォーカスを実行する。固定 TS の `ActionDispatcher.ts:214` と `SettingsDialog.vue:155` も同じ順。採用候補の `NativeTerminalBridge` はその `TermEntry.term` を描画に再利用し、入力は `TerminalRegistry.ts:405` の既存 `onData` から現行接続へ出る。
- **不具合の境界**。xterm 6 `src/browser/CoreBrowserTerminal.ts:378–384,1021–1027,1119–1132,1192–1210` は textarea の capture listener を使う。keydown は custom handler が消費する前にも `_keyDownSeen=true`、keyup は custom handler より先に false。focus が移ると keyup は元の textarea に届かず、`_handleTextAreaBlur:289–299` は textarea を空にするがキーの状態は残す。その状態で composed `insertText` が来ると `_inputEvent` は送らない。`CompositionHelper.ts:88–100,129–174` の別経路は textarea の内容から確定を拾うため、v5 の失敗ログだけで確定のどのイベントが消えたかは断定できない。失敗時にも DOM の capture trace を保存し、同じ確定が両経路から二重に送られないことまで見る。
- **今回の修正案**。端末の物理キーから来た `settings` だけ、keydown で従来の `KeyRouter` 判定と `preventDefault` を行い、同じ textarea が受け取った同じ物理キーの実 keyup（`KeyboardEvent.code`）で一度だけ `ActionDispatcher.run` を呼ぶ。xterm は callback より先に `_keyDownSeen` を解除するので、一致した release を consume すれば xterm の後続 `focus()` も走らない。待機は terminal attach に閉じ、repeats を消費し、事前 blur・接続または pane 失効・entry dispose・別入力で破棄する。解放時に元 textarea のフォーカスと同じ entry の資格を確認する。document で拾った keyup の再送、人工の modifier、タイマーで開く経路は使わない。設定ボタン・メニュー・ExtraKeys・端末外のショートカット、移動や分割、他のモーダルは従来の dispatch を使う。
- **依存側の候補**。焦点を失ったときに xterm 自身の keyup 前提の状態を解消する小修正なら、設定の開くタイミングを維持し、マウスや OS による blur にも対応する。xterm の再現ケースで確認してから修正済み版か固定版の最小パッチを選び、実際に解決される `lib/xterm.mjs` と同じ配布物、lock、テスト環境の整合を確認する。アプリは xterm の内部フラグに触れず、偽の keyup や合成 modifier も送らない。blur 時の通常入力、AltGr、デッドキーと IME 二重コミットを回帰確認する。
- **代表受入**。v5 と同じ隔離実 PTY で、設定を物理キーで開く → 設定内で入力する → 閉じて元 pane でかな変換・確定 → Enter。修正前の `\r` と比較し、修正後はアクション文字や設定欄の文字が漏れず、native `pane_input` が一回分の `かな\r`、画面に同じ PTY エコーを出す。設定をマウスで開くケースと、ダイアログを挟まない CDP かな入力も比較する。発火が物理キー解放時の一回であること、途中の blur/取り外しでは開かないこと、設定の初期フォーカスと閉じたときの復帰を確認する。通常文字、既存 paste/drop/リンク、設定内の IME が PTY に入らない既存 mobile typing も同じ回帰範囲。
