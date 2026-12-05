# T3 採用端末の入力モードと PTY 画像

固定 TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/{keys/KeyInputController,term/TerminalRegistry,term/MouseBridge}.ts` と Rust 版の採用候補・再構成画面を照合した。`t3-terminal-file-input.md` の画像貼り付けとファイル入力に続く設計。端末のキー・テキスト・マウス入力と、PTY が描くインライン画像を扱う。採用ブラウザへの下記の結線と実 PTY での確認は未完了。

## 端末入力

| 入口 | 既存の責務と結線 |
|---|---|
| キー | 採用 `KeyInputController.attach` の xterm custom handler 一箇所で、手動 paste、prefix、モード、割当、設定の実 keyup での dispatch を先に処理する。物理キーの通常 `pass` にだけ現行 `web/src/keyboard.ts` の `kittyKey` を差す。`null` は xterm に委ね、エンコードした押下・repeat・対応する release は既存 `preventDefault` と同じ経路で消費する。再構成 `TerminalPane.vue` の custom handler を別に登録すると元 handler を上書きする。AltGr・Dead/Process・IME 中のイベント、プラットフォーム標準の copy/paste は元の扱いを維持する。レイアウトは再構成画面の `navigator.keyboard.getLayoutMap()` の任意取得を共有する。追加キー・pending modifier の既存 `inject`／`modifiedByte` と明示的な `send` は採用側の入口を保つ。 |
| 文字・IME | 採用 `TerminalRegistry.create` の `term.onData` が文字・変換確定・制御列を送る。確定したテキストだけ、同じ端末で受理済みの `Snapshot.header.input` を使って `textInput` に通す。再構成画面の `composition`／`compositionFinishing`／`keyTextSent` と textarea の `insertText` 補完は、xterm 自身の `onData` に出ない OS テキストを扱う場合に共有する。再構成画面は `screenReaderMode: true` で補完しており、採用 `TerminalRegistry` はその指定がない。実ブラウザで `onData`、IME、テキストのみの入力の経路を確認する。補完を使う場合も、同じイベントの xterm 自身の確定・物理キーで送信済みのテキスト・変換中を除き、一回分だけ送る。同じ文字を続けて別操作で打つ場合は正しく二回届く。 |
| テキスト貼り付け | ブラウザ paste は採用 registry の capture で画像のみを分け、テキストは xterm の貼り付け処理へ渡す。メニュー・`Ctrl+Shift+V` のテキストは `NativeImageInput.pasteClipboard` → `term.paste`。`NativeDisplay` が DECSET 2004 を反映するので、この経路で括弧と改行変換を追加しない。`textInput` は unbracketed paste を IME と見間違えないよう、ブラウザ paste または `term.paste` の同期 `onData` に印を付ける。xterm を通らず直接挿入する現行転送だけ、`Client` 内の `pasteInput` を使う。 |
| UTF-8 マウス | `NativeDisplay` が反映する通常・SGR の DECSET は xterm が報告する。`mouse_utf8 && !mouse_sgr` でアプリが報告を要求する範囲に限り、再構成画面の座標・ボタン・クリック/drag/motion 判定と `utf8Mouse` を接続する。採用 `MouseBridge` が右クリックメニュー・リンク・ブラウザ選択の優先を決めた後、許可されたイベントを xterm の既定報告より手前で一回だけ送る。Shift による選択、Ctrl/Cmd+リンク、右ボタンを止めた後の release、範囲外の座標、マウス報告無しのスクロールは採用側の扱いを保つ。`TerminalRegistry` の `pointer` と同じく元 pane 宛てにし、`InputGate` の pane 作成保持へ入れない。`\x1b[I`/`\x1b[O` は従来のサイズ権限で扱い、IME の経路に通さない。 |

- 現行モードの送信元は `NativeComposition` の受理済み paint と、選択中の `TermEntry` の textarea。接続 epoch、pane/run、選択 revision、入力無効/モーダル、マウスでは操作した画面を照合する。通常入力と採用 `InputGate` の構造変更時の保持を維持する。元の run にしか意味を持たない入力は保持の付け替えに乗せず、`Client.input` の guard と FIFO で所有を保つ。Kitty release は同じ owner が端末へ送った押下に限り、prefix や UI が consume したキーを release だけ送る経路を作らない。接続が閉じた画面、run が替わった画面、出力用だけの面からキー・確定を送らない。`application_keypad` と `line_feed_new_line` は `NativeDisplay.modes` の設定配列の後、return式（`web/src/terminal.ts:89`）で既に反映されている（root一次照合で未接続という初稿を訂正）。既存実装を維持し、今回の結線だけで全動作を検証済みと扱わない。
- 画像の直接割当は `KeyInputController` の判定位置で、押下・反復・release を同じ物理キーとして追う。その押下の Kitty フォールバックは画像の読み取りを開始した時点のモードでエンコードし、通常の `prefixBytes` を使う場合も同じ転送キュー位置から一度送る。prefix 内の割当にはフォールバックを付けない。`NativeImageInput` の同期受付と `Client.inputClipboardImage.onFallback` を `clipboard-image.ts` の `acceptsFallback`／`acceptsRelease` へつなぐ。同 helper の `KeyV` 固定箇所は、直接割り当てられた物理 `code` を受け取れるようにする。画像成功時はその押下の Kitty の repeat/release を送らず、フォールバックが選ばれた場合は同じ owner でだけキュー上の順に送る。修飾キーを先に離した後の通常 repeat は、同じ有効な端末で実際に送った場合に release を持つ。focusout・ホスト切替・run 変更後に古い押下を拾って別端末へ送らない。document の物理 release 観測は押下の終了を記録するために使う。

## PTY 画像の購読と描画

- 候補 `web/candidate/native-composition.ts` の `Client` hooks には `inlineImages` がない。接続先と表示先を `NativeTerminalBridge` が所有する経路で有効にすると、`Client` は新規・更新の `pane_subscribe` に `inline_images` を出し、検証済みの `terminal_commit.graphics` を `Snapshot.graphics` として渡す。固定 TS の `TerminalRegistry.createImageAddon` は raw VT 上の Sixel/iTerm2を描く。固定 TS の `csp-wasm-images.spec.ts` ではサーバ変換後の Kitty もこの経路に入る。採用候補の `NativeDisplay` には標準化された行データが届くので、現行の `TerminalImages` とその二つの CSS 規則を採用画面へ接続する。候補 registry の `createImageAddon` は既存の `() => null` 指定口を使える。Web の通常 CSP は `img-src 'self' blob:` を許可済み。
- `NativeTerminalBridge` で `TermEntry` ごとに `NativeDisplay` と `TerminalImages` を同じ寿命で持つ。`NativeDisplay.apply` の完了後、元 commit の `current()`、entry、表示の所有が有効なら `display.paintedSnapshot()` で画像を更新する。元 commit は送信元の確認に使い、画像の行と参照は実際の描画に使った snapshot を選ぶ。`NativeDisplay` は履歴上限の適用と配色の合成で snapshot を複製するため、元 commit を直接使うと履歴 index と参照一致を誤る。配色の再描画でも描画完了後にこの関係を更新する。`Client` の `current()` は render hook の終了時に失効するので、後続の scroll/resize 用には受理済み描画の識別子と entry/接続/run/表示の所有を使う。古い非同期 paint が遅れて失効しても、新しい paint の画像を消さない。
- 再構成 `TerminalPane.vue` の `onScroll`、`onSelectionChange`、`onRender`、画面要素の `ResizeObserver` の結線を共有する。`TerminalImages.refresh` の rAF は更新時点の snapshot と表示の所有を再確認する。同じ run の有効な描画では URL を再利用し、置換・erase・graphics なしの commit・run 変更では `update/clear` で不要分を解放する。registry の最後の可視 holder の release、entry 置換・LRU 破棄、bridge reset では rAF・購読・観測と URL を解放する。再表示した同じ run は現在の購読と paint で復元する。タイルはポインタを取らず、カーソルと選択セルで既存の透過率を使う。

## 合格判定に使う既存試験

| 変更箇所 | 既存のケースと採用画面で観測するもの |
|---|---|
| キー・IME・paste | 固定 TS の `KeyInputController.test.ts` の action/consume/pass、追加キー、pending modifier と、現行 `web/tests/keyboard.test.ts` の Kitty disambiguation・event types・IME・paste。隔離実 PTY の mobile typing と T3 file-input の設定経由の再現を用い、採用画面から通常キー、設定ショートカットを挟んだかな確定、Kitty の press/repeat/release、文字だけの paste を native `pane_input` とエコーで照合する。one-shot modifier、IME と連続同字、モード解除後の通常入力、テキストを伴う画像 paste も見る。 |
| 画像貼り付けが横切るキー入力 | `web/tests/terminal-clipboard.spec.ts` の画像なし fallback、画像転送後の通常 repeat、フォーカス移動後の stale release、composition 中の paste を採用入口へ移す。同じ押下で画像パスと fallback が両方入らず、押したまま切り替えた別 pane に release や paste が漏れないことを観測する。 |
| UTF-8 mouse | `web/tests/keyboard.test.ts` の UTF-8 座標と固定 TS `MouseBridge.test.ts`／`keys-mouse-dialogs.spec.ts` の右クリック・リンクを利用する。採用画面で旧一バイト座標の範囲を超える報告、SGR 優先、設定に応じた右ボタンと Shift 選択、リンククリックが混ざらないことを確認する。 |
| 画像資産・描画 | `web/tests/inline-paint.spec.ts` の URL 解放・古い frame の失効と、`terminal-inline-images.spec.ts` の native subscribe→graphics commit→PNG 画素、選択・カーソル、erase、同一 run 再購読と別 run、画像を含む履歴スクロールを使う。採用画面ではさらに fit 後のタイル位置とサイズが文字セルに追従することを観測する。Kitty/Sixel の実 PTY は `terminal-kitty-images.spec.ts`／`terminal-sixel-images.spec.ts` の Chafa 入口から代表の画素・後続入力を確認する。再構成画面と fixture の合格は helper の根拠として扱う。 |

基本画面の current client と実 PTY を先に確認する。グラフ窓や別機器の画像・入力は、それぞれの current 購読・表示所有と入力接続がそろった面でのみ検証できる。
