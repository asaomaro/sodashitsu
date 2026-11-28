# 調査 · 実ChafaのKitty画像を端末で読む

実装の基点は現行SSH PNGを着地した `d028ac6d`。内部ソースと既存試験は変更前のものを確認した。Chafaの実出力はrootが取得した隔離packageと出力ファイルを参照した。 [要件](requirements.md) [既存SSH PNGの受入](../20261128-native-web-remote-inline-png/test-result.md)

## 調査の問い

- 実Chafaの出力はどの命令、符号化、分割境界を使うか。必要な応答、配置、取消はどう決まるか。
- 現在のRustではどこでAPCが処理され、PTYの読取り、終端、reset、run交代は誰が所有するか。
- 生RGBAと途中の保持を有界にしながら、現在のPNG資産・セル投影・SSH購読を使えるか。
- 通常Webと既存の固定run専用窓で画像の所有と入力・フォーカスをどう照合し、固定配布物の実画素をどこから観測できるか。

## 判明した事実

### 実Chafaの採取結果（非TTY予備採取と実TTYを区別）

- rootがUbuntu公式packageのChafa 1.14.0と必要ライブラリを隔離パスへ抽出した。`chafa -f kitty -s 4x2 --view-size 80x25 --animate off` と既存の画像fixtureでの成功出力を `.git/aidev-notification-fixtures/kitty-cli-primary/kitty-output-v2.bin` に保存した。packageの照合値、失敗を含むログ、正しい実行の証跡は同ディレクトリの `root-primary-notes.md` と `packages.sha256` にある。正式検証で使う同じ実CLIと配布候補の組合せは今後固定する。
- 保存された1,441バイトのSHA-256は `2e7142205feb8ff33c1ea2e08689a6a1f7e7e82d626df590531db0632e8f54dd`。カーソル非表示に続き、`a=T,f=32,s=32,v=8,c=4,r=1,m=1` の本文無しAPC、`m=1;` に続く本文684バイトのAPCを2件、`m=0` の本文無しAPC、改行、カーソル表示の順。APCは `ESC _ G` で始まり `ESC \` で終わる。2本文とも個別の末尾パディングがあり、個別復号で各512バイト、合計1,024バイト（32×8×4）になる。画素データに透明と半透明がある。明示id、照会、削除の出力はこの採取には無い。これは一回の実出力の観測であり、標準の全命令や別の起動条件の結論は下記の原典照合に委ねる。

### 原典・固定版との照合（rootが直接実施）

- rootは [公式Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/) のAPC・直接転送/分割・配置/応答と、[Chafa公式man](https://hpjansson.org/chafa/man/) を直読した。直接RGBAの寸法、4の倍数で分ける最大4,096バイトのBase64本文、最終chunkでの配置と完成までの非表示を確認した。既存セル画像と同じ命令だとは推測しない。
- 説明文と公式reference実装に二つの差がある。説明文はカーソルの下移動をrowsと記すが、公式 `handle_put_command` はrows-1と列+cols。説明文は両c/r指定でaspect維持と記すが、通常画像の描画branchは両指定のセル矩形へ独立にscaleする。rootが取得して同一性を確認した [公式reference固定版](https://github.com/kovidgoyal/kitty/blob/fbe30adec1de16416eff8a8e5f372a3db3e75155/kitty/graphics.c) の `handle_put_command` と `grman_update_layers` のnr/nc処理が根拠（SHA256 `3a908cca600ebaba01f90dd8ae474b3dbdfdaa0dc35807b5cf7e5d8eb355ce63`）。virtual/cell画像のaspect維持とは区別する。完全仕様準拠と称さず、今回の実CLIに使う明示c/rの支持範囲をdesignで文書化する。
- rootは固定TypeScript SHA `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/terminal/KittyGraphics.ts` 全510行と関連testsの該当箇所を直読した。`handleApc/appendPayload` は本文無し開始/終了と各本文の個別Base64復号、新commandでの保留破棄を扱う。`display/placement` の両c/r指定とrows-1/cols移動は上記referenceと一致する。TSのquery/store/place/delete・追加形式/圧縮までを今回の実出力から必要と断定しない。rawは指定長未満を拒否するが余剰を許す箇所があり、Rustの正確長・上限は明示する。
- rootが次に実openptyでChafaを再採取した。条件は25rows/80cols、720×450pixel、raw tty、TERM=xterm-256color。先の非TTY1,441バイトとは異なり、実TTYの既存PNGは `a=T,f=32,s=36,v=18,c=4,r=1,m=1`、分割本文、本文無しm=0の3,574バイトとなりexit0。同じコマンドとサイズ条件を `.git/aidev-notification-fixtures/kitty-cli-primary/kitty-pty-observation.json` と `kitty-pty-output.bin` に保存。セル寸法が出力を変えることを実測しており、配布受入は実PTYを使う。
- 追加のopaque B(16,160,240,255)1×1 PNGを `--stretch -s4x2` で処理した実TTY出力はf32/s36/v36/c4/r2、13 APC/7,083バイト、exit0。各本文を復号した5,184バイトの中心画素は(15,159,239,255)、一部周辺alphaは243だった。Chafa自身の変換があるため、ブラウザー/WebKitの期待色を入力PNGの色と同一視せず、実CLIの採取raw/合成値を使う。証跡は同dirの `kitty-opaque-pty-output.bin` / observation.json。人工APCと実CLIの成功を混同しない。

### RustのPTYと画像の所有

- `third_party/vte/src/lib.rs::{advance_esc,change_state,anywhere}` は `ESC _` を `SosPmApcString` に入れ、APC本文を意味処理へ渡さない。OSC/DCSにはSTを複数読み取りにまたがって処理する `PendingString` があり、別ESC・CAN/SUBなどは既存パーサーに分岐がある。`ansi.rs::osc_dispatch_with_control` のOSC 1337は `Handler::inline_image` に入る。`ansi.rs::{Processor::advance,stop_sync_internal}` は通常の出力と同期更新の保留バッファを同じParserへ入れる。APCのVT終端と、画像メッセージの複数APCにわたる転送確定は別の境界になり得る。
- 実行中のPTYは `crates/server/src/runtime/panes/owner.rs::prepare_start` で新しい `LiveSession` を作る。`crates/terminal/src/live.rs::{new,feed}` はPTYの読取り単位に上限を置き、複数の入力を同じProcessorへ送り、現在の同期更新の期限を扱う。`Session::advance_input` はこのバイト列を `parser.advance(&mut term, bytes)` で処理する。WSやブラウザーにはPTYの未加工APCを流さない。既存の画像採用は `third_party/alacritty_terminal/src/term/mod.rs::inline_image`。画像枠を調べ、受理した画像を現在の列からセルへ置き、必要に応じて行送りする。右端の切詰め、通常/代替、消去とresetは `Term::{inline_image,swap_alt,clear_screen,reset_state}` と既存端末試験が確認の出発点。
- 現 `LiveSession::finish_input` は同期更新があればflushする。明示の未完APC破棄は存在しない。PTY EOFで `owner.rs` は `finish_input` を呼び、完了後に `FinalPane { terminal: Some(terminal), ... }` として表示済みの端末を返す。したがって、run交代で新端末を作る事実だけから、終了して表示を保持中の未完転送が解放されるとは言えない。`Term::reset_state` は通常/代替gridを初期化する。追加の画像保留がgrid外に残る設計なら、取消・reset・EOFの扱いを別に定める。`hub.rs::{start_terminal,Operation::Observe}` は新runの状態と観測対象の現在runを区別する。
- `crates/terminal/src/events.rs::State::event` は `Event::PtyWrite` を `ResponseRole::Owner` にだけ受け入れる。同 `lib.rs::Responses` は1,024件・64KiBを上限とし、超過は既存の失敗経路へ進む。`owner.rs` も同規模の有界な書込み待ちを持ち、`terminal.take_responses()` の結果だけを所有PTYへ `try_write` する。閉鎖中の応答は捨てる。応答を実装する場合の入口であり、採取したChafaが成功やエラーの応答を必要とするかは確認待ち。エラー入力に無制限に応答すると、既存応答枠を消費して文字の継続要件に触れる。

### 既存の資源予算・投影・描画

- `third_party/alacritty_terminal/src/term/inline_image.rs::{InlineImages,valid_png,strip_metadata}` はiTerm2の完成PNG48,000バイト、辺1,024、64,000画素、最大1,024セル、通常/代替/履歴を合わせた8資産を管理する。資産はセルから `Arc`、保有表から `Weak` で参照する。`term/mod.rs::inline_image` は枠が埋まると到達不能のキャッシュ行を外して再確認する。`third_party/alacritty_terminal/Cargo.toml` には現行の `png` 依存がある。完成PNGへの符号化と資産化は検討できるが、RGBA入力、各Base64本文、合計転送量、作業領域、符号化済みPNGの予算を別々に扱う。
- `crates/terminal/src/render/images.rs::{GraphicsRow::capture,RenderSnapshot::graphics}` は画像資産と行キー・セル区間を既存の通常/代替バッファから組み立てる。`crates/server/src/runtime/ws.rs::{display,finish_display,PaneSubscribe}` は現在の正規端末購読にだけ任意 `graphics` を添え、1MiBフレーム・16MiB取引に入らなければ文字を確定する。選択したSSH先も同じWS取引と既存のMux・認可・ACKを使う。`web/src/protocol.ts::{inlineGraphics,TerminalModel}` はPNG資産と行キーを同じscopeの購読から受け、pane/run/sequenceを確認する。 [SSH PNG設計](../20261128-native-web-remote-inline-png/design.md)
- `web/src/components/WorkspaceSession.vue` は通常・選択SSHで画像をオプトインする。`AgentTerminalWindow.vue` は既に `TerminalPane` を共用するが、`Client` に `inlineImages` を指定していない。`web/src/App.vue` の専用ルートと `web/src/desktop-agent-target.ts::desktopAgentPane`、`AgentTerminalWindow.vue::{current,render}`、`web/src/client.ts` の `terminalTarget` が固定workspace/pane/runを確認する。`crates/desktop-assistant/src/webview_main.rs` は正規のローカルoriginを受け、`#soda-native-agent=…&pane=…&run=…` を作る。既存の認証・入出力向けの所有確認を保った画像オプトインが起点。
- `web/src/components/TerminalPane.vue::apply` は既存の描画所有を確認して文字を描いてから画像を採用する。`web/src/terminal-images.ts::TerminalImages` は現在のviewportと行キーで再描画し、破棄した資産のBlob URLを解放する。`.terminal-inline-images` は `web/src/style.css` で `pointer-events:none`、DOMは `aria-hidden`。フォーカスを取得する要素を増やさずに通常端末がクリック・選択・履歴・通常入力を扱う。既存ローカル画像と同じ開閉・採用・巻戻しを行い、専用窓では実runが変われば現在の画像は残らない。固定版の通常端末画像addon/Registryと同じ既存端末操作の連続性を採る（前workのroot一次照合を継承）。新規の画像dialogを作らないためAPG dialogの新設計は不要。 [既存ローカル画像試験](../../../web/tests/terminal-inline-images.spec.ts) [既存SSH画像試験](../../../web/tests/machine-terminal-inline-images.spec.ts)

### セルの寸法と符号化の実現性

- `TerminalPane.vue::fit` はCSS pixelと列/行を測り、列/行が変わる場合に通知する。`ResizeScheduler` と現在runのHTTP/bridgeからownerがPTYのwinsizeを更新し、整数cell寸法を `QueryContext` へ渡す。`events.rs::State::event` のOwner照会はCSI14t/16tへこの値を使うが、現在のAlacritty Termの画像配置には届かない。初期0や同じ列/行のpixel変化は留保する。根拠は `web/src/components/TerminalPane.vue::fit`、`web/src/resize.ts::ResizeScheduler`、`crates/server/src/runtime/panes/owner.rs` のresize/QueryContext、`crates/terminal/src/{context,events}.rs`。Solの内部調査をrootもcontext/eventsで照合した。
- `TerminalImages.paint` は受けたPNG全体をassetのcols/rows矩形へ描く。明示c/rで既存セル層へ結ぶ候補なら、新しい自動寸法/画像geometry wireやkernelへのpixel連携を必要条件にしない。実TTYのChafaが現在winsizeから整形することと、別observer/再描画先でcell pixelが同じとは限らないことを区別する。通常referenceの両c/rと既存層の矩形scale、任意のaspect保持の一般化を混ぜない。 [内部の起点](../../../web/src/terminal-images.ts)
- 現依存 `png=0.18.1` はRGBA8bitを符号化でき、`Encoder<W: Write>` は有限出力先を使える。rootが [固定版公式API](https://docs.rs/png/0.18.1/png/struct.Encoder.html) とローカル依存の `src/encoder.rs::{write_image_data,stream_writer_with_size}` を直接確認した。単発write_image_dataは圧縮結果Vecを内部で作るため、出力先48,000バイト制限だけを符号化中の全作業領域の制限とは扱わない。stream writerは固定chunk単位と行単位の作業にできる候補。新依存や別画像HTTPは不要で、入力RGBA・codec作業・完成PNGの各予算はdesignで区別する。
- `LiveSession::next_deadline/flush_expired` とownerの待機は、現在は同期更新の期限を駆動する。画像未完の放置を回収するなら同じ所有ループの期限へ結び、出力が止まっても回収されることを検証する。EOFではsync保留をflushした後に、残るAPC/画像保留の解放を完了させる必要がある。rootが `live.rs::{finish_input,next_deadline,flush_expired}`、`vte::Parser` と `ansi::Perform::cancel` を直接確認した。

### 固定配布物と専用窓での検証入口

- `scripts/machine_web_fixture.py::{main,RestartablePeer}` の画像用入口は隔離A/Bと実OpenSSH、scope交代・物理再接続を作る。`web/tests/{terminal-inline-images,machine-terminal-inline-images}.spec.ts` は実PTYと、ブラウザーの画素・出力文字、送受信を観測する。`scripts/smoke --web-remote-inline-png` は前workの固定配布入口。ChafaはPTYコマンドとして動かし、失敗用APC fixtureはパーサーの境界検証に使える。
- `scripts/smoke_desktop_agent_webview.py::{main,current_run,invalid_launches,replaced_run,run_changed_before_subscribe}` は隔離X11/セッションバス、実Wry/WebKitGTK、配布Vue、AT-SPIの可視文字・XTestのキー、専用ルートの管理WS・対象run、終了後の解放を検証する。`current_run` の `pane_subscribe` は現在のparams全体を照合しているので、オプトイン後も同じworkspace/pane/runだけが選ばれることを保って更新する。既存結果の画像貼付はファイル入力方向の試験で、現在の画像出力の実画素を証明しない。画素の取得候補は `scripts/smoke_desktop_screenshot.py::capture` のAT-SPI screen座標と `Gdk.pixbuf_get_from_window`。これを専用窓内の既知領域へ使えるかは配布fixtureで確認する。 [既存専用窓の検証結果](../20261122-native-desktop-agent-webview/test-result.md)

## 影響範囲と実装アンカー

| 作業の候補 | 内部ソースの起点 | 試験の入口 |
| --- | --- | --- |
| 実ChafaのAPC・分割・RGBA採用と回収 | `third_party/vte/src/{lib,ansi}.rs` の `Parser`/`Perform`/`Processor`/`Handler`、`third_party/alacritty_terminal/src/term/{mod,inline_image}.rs`、`crates/terminal/src/{live,lib,events}.rs`、`crates/server/src/runtime/panes/{owner,hub}.rs` | 採取APC、VTEの終端/分割、`crates/terminal/src/live.rs` の `inline_png_*` とOwner/Replica、PTY EOF/restart |
| 既存WS投影と通常Web・固定run窓 | `crates/terminal/src/render/images.rs`、`crates/server/src/runtime/ws.rs::{finish_display,PaneSubscribe}`、`web/src/components/{WorkspaceSession,AgentTerminalWindow,TerminalPane}.vue`、`web/src/{client,protocol,terminal-images,desktop-agent-target}.ts` | `inline_png_commit_preserves_text_at_frame_and_transaction_limits`、実Muxの `bridge/service_tests/inline_png.rs`、既存Web所有試験 |
| 配布の実Chafa/OpenSSH/ブラウザー・専用窓 | `scripts/{machine_web_fixture,smoke_desktop_agent_webview,smoke_desktop_screenshot}.py`、`web/tests/{terminal-inline-images,machine-terminal-inline-images}.spec.ts`、`scripts/smoke` の画像/専用窓入口 | A/Bの実画素と同run入力、固定WebKit窓の可視文字・画素と物理キー、同run観測と別run不採用、固定コミット起動 |

## 実現性と実装時の注意

- 採取バイトの各Base64本文には独立した末尾パディングがある。パディングも含めて本文を連結して一度だけ復号する構成では、この成功出力を処理できない。本文無しの開始と完了、連続したAPCと別の文字制御を含む実際の順番で検証する。実CLIの画素、履歴と次のコマンドは利用者が見るブラウザー・実WebKitで観測する。
- 候補の生RGBA→PNGで、入力サイズに加えて符号化中の出力と完成PNGを別に抑えられるかを設計で確認する。既存のPNG上限・資産枠・WS取引は要件上維持する。APCの不正入力により既存 `terminal_resource_limit` や `query_capacity` で通常PTYを止めないよう、画像転送側の拒否と既存PTY全体の障害を区別する。
- WebKitの画素観測は、既知の有色領域またはアルファ合成後の期待色を固定して試験する。通常の表示に詳細な測定用エンドポイントや開発者用のDOMを追加する必要はない。ブラウザーから送られたACKやAT-SPIの文字だけでは描いた画素の根拠にならない。 [E2E観測規約](../../conventions/e2e-observe-browser.md)

## designへの申し送り

- 原典、実CLI、既存の資源予算を揃えた上で、直接転送の必要命令、カーソル、完了と取消、応答の候補、入力の数値予算を確定する。画像途中の保持はパーサーのAPC状態と分割画像の保留を区別し、CAN/SUB、別ESC、破損、reset、EOF、run交代をそれぞれ扱う。既存の同期更新とPTYのバイト順を使う。通常/代替、右端/下端、文字上書きでiTerm2と意味が異なる箇所は原典と実出力を根拠にする。
- 既存のセル画像資産とWSを再利用できる範囲ではwire、Mux、rendererを共用する。専用窓は画像オプトインと同run回帰を今回の利用単位に含める。正常、無効/超過、未完中止と復帰、専用窓での可視画素と入力を、表の三つの作業で共同受入する。

### 支持範囲と数値のdesign候補（現実装ではない）

- 実Chafaの支持範囲を明示a=T、直接t=dまたは省略、f32 RGBA、正のs/vと両c/r、m分割/本文無し開始終了に絞る候補。IDの保存/別配置/query・圧縮/他format・crop/offset/z・自動寸法やC=1は実出力に無いので、そのまま「Kitty全体対応」とはしない。成功・失敗応答もIDを持つ取引を支持する場合に限って必要性を判断する。
- 既存64,000画素からRGBAは最大256,000論理バイトと導ける。APC本文のBase64上限4,096に有限header枠、1転送1保留と有限command数、固定期限、完成PNG48,000を別々に置く案。Chafaは512byte程度に分割するため、最大入力を受けるcommand数は少なくとも500超を考慮する。空chunkの反復も数と期限を消費させる。数値の最終選択と拒否/取消状態はdesignで確定する。
- 普通の文字を別lexerへ二重に流すのではなく、現在VTEのAPC/ST/CAN/SUBと同期順序の中で有界な画像処理を行う。支持しない指定を画像だけの拒否として扱い、旧保留を失効させて次の有効command/文字へ復帰する。失効は完成済みセル画像と未完の転送を区別する。

### design着手時の追加一次確認 · 期限の意味を分ける

rootが `crates/server/src/runtime/panes/owner.rs` の全 `next_deadline` 利用箇所を直接読んだ。`next_deadline` は現在sync期限を表し、1389のgraph/input current、1578のreview_output、1677のforeground判定、1883のgraphmaterialで同期画面が確定していないこととして使う。1968〜1988の期限flushは `prompt.changing_screen` と描画/観測更新へ結び、2049の配列ではownerの次の待機期限になる。画像の未完期限を既存メソッドへそのまま足すと、未完画像だけで通常の画面/入力のreadinessを変えてしまう。

画像の保留を回収する期限と、既存の同期描画の不確定を分離する必要がある。既存sync判定を維持した別のgraphics期限をownerの待機へ加える、画像回収だけでは画面/観測変更を発生させない、EOFはsync flush後に画像/APC保留を捨てることをdesignへ申し送る。新しい周期pollや別所有ループを加える必要はない。これは設計時の追加読解で分かった既存契約であり、まだコード変更していない。

## 実採取のBase64末尾ビット（T1でrootが追加照合）

- 固定PTY採取 `kitty-opaque-pty-output.bin` はSHA-256 `6d4a0ec01e82d2caa2dc987b2182e77955a55cba47d0948fd6cb0c45a5b125b2`。13 APC中11本文のうち先頭10個（各512 raw bytes）の末尾 `/w+f7/P=` は、同じrawを再符号化した `/w+f7/M=` と異なる。低2bitが非0でRust `base64=0.22.1` のSTANDARDが拒否する。Pythonの `validate=True` は文字集合とpaddingの検査であり、末尾pad bitの正規性まで保証しない。先の「厳密」の説明はこの意味に限る。
- rootは [RFC 4648 §3.5](https://www.rfc-editor.org/rfc/rfc4648#section-3.5) を直読。encoderにはpad bitを0にする要件があるが、decoderの非0拒否は選択できる。[Chafa 1.14.0のbase64実装](https://github.com/hpjansson/chafa/blob/1.14.0/chafa/internal/chafa-base64.c#L97) の2 byte端処理も直読した。保存原典SHA-256 `beb3fd667e0e8c9395c4048da132bb7bab756107f0336e4ea0b35ab1506558e4`。元画像の意図した値を逆算して修復せず、受信時に通常のBase64として得られるrawを採用する。採取のchunk末尾alpha243と通常中央alpha255もこのrawのまま扱う。
- rootが固定依存 `base64-0.22.1/src/engine/general_purpose/mod.rs:246–310` を直読。`GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true)` は `DecodePaddingMode::RequireCanonical` と標準alphabetを保ち、最後の出力外bitの検査だけを緩める。Kitty本文にだけ適用し、既存OSC 1337や他プロトコルのdecodeは変えない。
- 証跡は `.git/aidev-notification-fixtures/kitty-cli-primary/{chafa-pad-bit-primary.json,chafa-1.14.0-base64.c,chafa-pad-bit-decision.md}`。実採取の初回失敗はtest-resultに修正前の生ログを保持。元APCと同rawのcanonical APCの等価、欠損/過剰/途中padding、異alphabet/空白の拒否を局所検証する。
