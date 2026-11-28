# 調査: 通常TUIの履歴・選択・コピー

## 調査の問い

- Q1: 現行投影で履歴を読み、位置/選択を追跡できるか。TSのロジックをどこへ移すか。
- Q2: 文字・画像・カーソルとマウス座標を同じviewportに揃える起点はどこか。
- Q3: 閲覧中の入力所有と退出後の描画/ACK、機器/run変更の解除はどこで担保するか。
- Q4: コピーと外側マウスモードの実現性・許可・復元、操作パターンと実観測はどう確かめるか。

## 判明した事実

### F1 · 履歴は現在の投影に含まれ、表示だけが履歴を除いている

`terminal/src/render.rs::RenderBuffer` は履歴の古い行から画面行までを順に持つ。TUIの `projection.rs::Buffer` はhistory/cursor/lines、Snapshotは通常/代替の両バッファと行表を保持する。検査はhistory上限10,000と既存cell/byte予算を使う。`screen.rs:276::viewport` は `lines[history..]` の後にカーソルを含む表示範囲を選び、過去行は描画しない。履歴を追加取得するAPIや保存形式を作る必要があるという根拠はない。 [現行型](../../../crates/tui/src/projection.rs) [生成側](../../../crates/terminal/src/render.rs)

### F2 · 行keyは内容hashやドメインIDではなく、変更で更新されるopaque stamp

`third_party/alacritty_terminal/src/grid/row.rs:17::RowStamp` は内部id/revisionを持ち、touchでrevisionを増やす。`render.rs:579` はstamp.tokenをkeyにし、TUIの `RowKey` は最大64bytesのopaque文字列として検査する。ドメインのUUIDを置き換えるものではなく、接続先をまたいで一意という契約もない。行内容が変わればkeyも変わるため、TSのxterm markerをそのまま移植できない。全文keyが失われた選択は破棄する等の契約をdesignで決める。数値prefixをclientで解析して別の安定IDとみなす必要はない。 [kernel](../../../third_party/alacritty_terminal/src/grid/row.rs) [TUI](../../../crates/tui/src/projection.rs)

### F3 · セル幅・結合文字と折返しの情報は現在のwireにある

`projection.rs:281::Row` はUTF8 text、セル幅/byte長を詰めたcells、stylesとwrappedを受ける。幅0/2の組と文字の妥当性を検査し、`Row::columns` が各セルを返す。wrappedは現在 `_wrapped` として保持されるが本文抽出へは使わない。固定TSの `term/bufferText.ts::{rowCells,snapCol,rangeText,logicalLine,wordRange,foldCase}` はセル単位の抽出、折返し継続と全角送りの空き、論理行と検索位置の対応を実装している。UTF16添字補正はTS固有であり、Rustの文字/byte位置へ置き換える。内容の移動・抽出・検索を新規に考え直す前にこの処理を参照する。

### F4 · 文字と画像は同じVisibleBodyを通る

`screen.rs:117::VisibleBody` はsnapshot、area、columns、行key列、cursorを束ね、`visible_body` を `pane_body` / `pane_cursor` が使う。`graphics.rs:480::plan` も同じ行key列と座標で画像を切り出す。閲覧viewportと選択の追加は、文字だけを別にずらすと画像やクリック位置が不一致になる。現行の共有bodyを拡張する起点がある。 [画面](../../../crates/tui/src/screen.rs) [画像](../../../crates/tui/src/graphics.rs)

### F5 · 外側マウスは現行decoderでreportとして捨てられ、入力所有は既存Interactiveにある

`input.rs:936–962::token` はX10/SGRのマウスをReport/Ignoreへ分類し、Action/LocalActionに本文閲覧やマウスはない。`Interactive::{begin_overlay,suspend_input,begin_switch,ready}` は部分入力と貼付けの境界を保ってpane入力を止める。`Job` の既存queueはキー/貼付け/画像取得、64KiB/32jobsであり、マウスの旧座標やmodeを持つ型はない。新たに取り込むマウスは枠・viewport・現在性の確認前にopaqueキーへ混ぜない。 [decoder](../../../crates/tui/src/input.rs) [所有](../../../crates/tui/src/interactive.rs)

### F6 · アプリの現行modeは投影にあり、再符号化は必要

`terminal/src/render.rs:232::InputModes` はmouse_click/motion/drag/sgr/utf8とalternate_scroll等を現行の型で配信する。外側SGRをそのまま全アプリへ渡す契約ではない。固定TS `input/mouse.ts::wheel` は本文のpane座標へ変換し、アプリ要求があるときだけforward、通常の本文では3行の履歴移動、代替画面は矢印入力へ分ける。新要件では閲覧中の所有と末尾移動による自動解除を明確化しているため、そこはTSの受信イベントを逐語再現せず現在の契約へ合わせる。

### F7 · 現行の再開・機器切替に描画/ACKとrealm/runの境界がある

`view/tab.rs:1977::resume_input` は保留した遷移や描画/ACKがある間、入力を解禁しない。`present` はgraphicsを含む描画後に同じstampをACKする。`suspend_for_switch` / `display_tab` は投影・キューを作り直す。前workの `view/tab/machine.rs` はLive/Disconnected、scope/realm・全pane/runの証明と新規描画/ACKを経る。Signalsはmachineへの交換で移されるため、そこへ閲覧状態を入れるなら明示解除が必要。copyの現在性はTargetだけでなくrealm/WS・表示世代も併せて扱う。 [Viewer](../../../crates/tui/src/view/tab.rs) [機器](../../../crates/tui/src/view/tab/machine.rs)

### F8 · 外側のmode query/restoreは拡張が必要で、排他的なmodeも復元対象になる

`tty.rs:76` のqueryは25/1049と対話時2004、`query_modes` は200msで対応する返答を読む。`restore_sequence` は所有したpaste・画像・代替画面・cursorを戻すが、mouseの所有はない。`Terminal::write` はwriter lockと2200msの期限を持つ。[現行TTY](../../../crates/tui/src/tty.rs)

外部一次仕様は、DECRQMの返答がmodeの状態を表し、mouseのtrackingとencodingがそれぞれ排他的であること、SGRがセル座標とpress/releaseを分けることを定義している。コピーのOSC52はbase64選択データを設定し、端末の許可に依存する。[Xterm一次仕様](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)

主担当が製品を一切起動せず、隔離Xvfb上の実Kittyで二つの対照を行った。既定状態のr1と、1003/1016を既に有効にしたr2の両方で、1002/1006を有効にしてから元のmode集合とtermiosへ復元した。r2では1002/1006の設定に伴って1003/1016がresetへ変わった。追加した二modeを単にresetするだけでは元状態へ戻らないことが実観測から分かる。認識されなかった9/1001/1015は値0であり、全modeが対応済みという前提は置かない。これはKittyの対照であり、Sodaの復元実装や全端末の証明ではない。 [観測r1](evidence/terminal-probe-r1/observations.json) [観測r2](evidence/terminal-probe-r2/observations.json)

### F9 · コピー経路は送信と外側の保存を区別する必要がある

固定TS `clipboard.ts::{osc52,writeClipboardTool}` はOSC52と、非SSHのローカルOS helperの二経路を持つ。helperは2秒を既定とし、xclip/wl-copyが裏で選択を保持するためstdoutを待たない構造になっている。現行Rust `clipboard.rs::local_source` にもSSH/WSLの除外・ローカルDISPLAY検査・Wayland座席の検査と期限付き子回収があるが、画像のread専用でtextのwriteはない。 [現在の取得](../../../crates/tui/src/clipboard.rs)

Kittyの一次文書はwrite/readの許可を別に設定する。主担当は実際の配布物の `options/definition.py:3064` と `window.py::clipboard_control` も読み、制御がclipboard managerへ渡ることを確認した。[Kittyの許可](https://sw.kovidgoyal.net/kitty/conf/#opt-kitty.clipboard_control)

r1/r2の実KittyでOSC52の47bytes（日本語と結合文字を含む）を出し、同じ隔離displayの実xclipでbyte一致を確認した。製品未起動・許可済み端末のfeasibilityに限る。OSC52のwriteには外側保存を確定する通常のACKがなく、単にTTY出力できたことを「外側コピー完了」の証明へ替えない。許可されない場合の案内や、OS helperを追加する場合の子の所有・期限をdesignで明示する。

### F10 · 操作パターンは固定TSとtmuxに共通点がある

| 観点 | 固定TS CopyMode/CopyTarget | tmux一次文書 | 本workで合わせる条件 |
| --- | --- | --- | --- |
| 開く/位置 | prefix+[、履歴へ移動 | prefix+[、位置と履歴数の表示 | 通常入口のCtrl+B [、閲覧状態と位置を表示 |
| 選択/コピー | v/SpaceとV、y/Enter | Space、Enterでcopy後退出（vi） | キーとマウスで同じ文字範囲を扱う |
| 取消/終了 | Escは選択解除、q終了 | Esc解除、q終了（vi） | 検索→選択→終了を区別。Ctrl+B qは製品終了 |
| 検索/移動 | /?とn/N、h/j/k/l、page等 | 検索・page・history top/bottom | ACのページ/両端/行選択を取りこぼさない |

tmuxには末尾で抜けるかの設定もある。本workは要件の閲覧所有を守るため、末尾へ動かすだけでは終了しない。[tmux一次文書](https://man.openbsd.org/tmux.1)

### F11 · nativeの折返しは行末側で、全角送りの空きは現在の行データで識別不能になる

Solの設計調査で見つかった差異を主担当が元sourceで直接追認した。`BufferView::wrapped`（view.rs:209）は当該行末のWRAPLINEであり、固定TSの「次行のisWrapped」と向きが異なる。kernel（term/mod.rs:1300）は全角を次行へ送る際、LEADING_WIDE_CHAR_SPACER付きの実スペースを書き、wraplineする。`CellRef::width` はこのflagを扱わず幅1、`RenderCache::row` はflagを落としてスペースとして送る。したがって幅4の `abc界` の送り用空きと、`abc 界` の実スペースは、既存のtext/cells/styles/wrappedだけでは同じ行として届き得る。クライアントの次行幅からの推測では正確なコピーを区別できない。 [wrapped](../../../crates/terminal/src/view.rs) [生成](../../../third_party/alacritty_terminal/src/term/mod.rs) [投影](../../../crates/terminal/src/render.rs)

設計への申し送りとして、現行rowへ必須bool `wide_wrap_pad` を加え、native flagを型付きの意味へ変換する案を主担当が了承した。新RPCや履歴保存の追加は不要で、opaque keyの解釈にも依存しない。`web/src/protocol.ts:258` とTUIのstrict row parser、すべての現行fixtureも同時に追随する。省略時false等の後方互換は作らない。これは実行での受入ではなくsource上の情報不足の確認であり、実kernelから両文字列を生成して区別する検証を実装後に行う。

コピー経路は当面OSC52が対応する外側端末へ絞る方向を主担当が了承した。固定TSにローカルOShelperがある事実はF9のとおりで、同等対応済みとは扱わない。主担当が実xclipのmanを直接読むと既定でbackgroundへforkして選択所有を保持する。wl-clipboardの公式manもbackground所有、seat選択、環境によって待機する場合を説明する。端末コピーの本workで未検証のhelper所有まで受入に含めず、VTE等の非対応端末とローカルhelperは明示的な残範囲とする。[wl-clipboard一次man](https://raw.githubusercontent.com/bugaevc/wl-clipboard/master/data/wl-clipboard.1)（xclipは実行環境の `/usr/share/man/man1/xclip.1.gz`）

### F12 · 現行LocalActionの単一returnを正常マウスへそのまま拡張できない

主担当が `Interactive::route`（interactive.rs:182–328）を再読した。通常の各キーはqueueへ積む一方、ローカル操作は `Some(LocalAction)` を返した時点で同readの残りのActionを処理しない。これは既存のモード境界には適合するが、マウス報告を単一LocalActionとして追加しただけでは通常アプリの押下+解放やキー+マウスの同readを欠落/並べ替えさせ得る。新しい実装では、有限の型付きイベントbatch/継続APIで順序を保ち、破棄するのは閲覧や検索・選択等の境界を越えた残りに限定する。これは未実装の危険箇所であり、現行製品に通常マウス配送があるという主張ではない。[現行のroute](../../../crates/tui/src/interactive.rs) architectureと同read fixtureで対応を確認する。

## 影響範囲 / 実装アンカー

- A1: `crates/tui/src/projection.rs::{Row,Snapshot,Buffer,RowKey}` — 現在のセル/折返し・履歴の読み出し。行keyの内部解釈は増やさない。F11の必須boolは `crates/terminal/src/render.rs::RenderRow/RenderCache::row`、`web/src/protocol.ts::Row/row` と現行fixtureの同時更新が必要。
- A2: `crates/tui/src/screen.rs::{VisibleBody,visible_body,pane_body,pane_cursor,paint,viewport}`、`graphics.rs::plan` — 本文・選択・カーソル・画像・マウス座標が同じviewportを使う起点。
- A3: `crates/tui/src/input.rs::{Action,Overlay,Decoder::feed,route_key,token,terminal_report}`、`interactive.rs::{Job,LocalAction,read,route,begin_overlay,suspend_input,ready}` — 閲覧とマウスの入力分類・隔離・再開。
- A4: `crates/tui/src/view/tab.rs::{Viewer,Signals,drive,present,redraw,resume_input,suspend_for_switch,display_tab}`、`view/tab/machine.rs::{drive,finish_machine_handoff}` — 現在のpane/realm/runへ結び付ける。閲覧・コピーの新しいmoduleは同じ近傍に置ける。
- A5: `crates/tui/src/tty.rs::{Modes,ModeReply,query_modes,enter,write,restore_sequence,restore}` — 外側modeの安全な取得・所有・復元とOSC出力。`clipboard.rs::local_source` はhelperを検討する場合の現行の安全条件。
- A6: `scripts/smoke_terminal_machine_selection.py`、`smoke_terminal_inline_images.py`、`smoke_terminal_clipboard.py::x11`、`smoke_desktop_webview_ime.py::run_isolated_ime` — 実SSH/Kitty/XTest・clipboard・private namespaceの既存fixture。新しい通常入口の試験と `scripts/smoke` / `.aidev/config.yml`、`docs/tui.md` へ接続する。

## 実現性 / リスク

履歴・セル・画像は現行投影を再利用でき、コピーとmode復元は実端末単独対照で実現性を確認した。製品は未実装・未ビルド・未受入。位置/選択を失った際の解除、copy中も受信する描画/ACK、外側modeの不明/恒久状態と排他関係、コピー要求の受付前後、旧座標のqueueを具体化しないと境界が壊れる。

## 実装時の注意 / designへの申し送り

- TSのロジックとの対応表をdesign/tasksに残す。セル幅やwrappedを文字列添字だけで代用しない。keyのprefixを解析してTS markerと同じものを作らない。
- 内部/外部modeを混ぜない。外側はSGRを取得しても、paneへ送る際は現在InputModesと内容座標、表示・入力の所有を再検査する。閲覧所有中はアプリ要求が変わっても送らない。
- 画像planと文字viewportを共通にする。古い画像や選択表示を返すことと、現在runへの入力可否の確認を分ける。
- 初期案として検索語・抽出・OSC出力の上限を明示し、範囲超過を部分コピー成功にしない。OSC52だけか、ローカルhelperも使うかを到達可能性と子の所有を根拠に決める。外側が保存したかを確認できない経路では表示文言もその限界に合わせる。
- taskは利用経路内の責任でまとめ、単独のキーやmotionごとのworkへ割らない。実描画/clipboard/PTYの結合と製品条件の負対照を同じworkで検証する。
- `.git/aidev-notification-fixtures/tui-scrollback-primary/` はrootの原記録。evidenceには対照のdriver/child/runner、コマンド・終了コード・tool応答・観測とsource hashを保存する。元repo・固定TSと稼働状態は変更していない。CargoやSodaは今回の調査で起動していない。

### 追加対照r3（不成立）

主担当の許可拒否対照は `clipboard_control=` の空設定が実Kittyに拒否され、既定の許可を維持したためコピー保持の待機が失敗した。これは許可拒否での製品挙動や端末不具合の証明ではない。driverと生ログをevidence/terminal-probe-r3へ保存し、受入に加算しない。実配布物の設定parserを直接確認して、writeを含まない非空の許可集合で対照し直す。

```text
Ignoring invalid config line: 'clipboard_control'
AssertionError: private fixture deadline
```

追加対照r4は `clipboard_control=read-clipboard` でwrite許可を外し、同じOSC52と後続mode queryの応答を通した。既存のprivate clipboard seedが変わらず `copy_allowed=false / request_saved=false / clipboard_exact=true`、mode集合とtermios復元も合格した。TTY出力や後続queryの成立が外側の保存成功を保証しないことを、製品を起動せずに実観測した。これは対応端末のfeasibility/許可の対照であり、Soda実装の試験数には加算しない。 [r4観測](evidence/terminal-probe-r4/observations.json)

### F13 · 実装中の私設PTYと復帰計測の追加確認

- 16byteのマウス設定writeを実PTYの容量で部分writeにする独立probeは成立しなかった。容量を充填・一部排出しても16byte全体が書かれたため、このprobeを部分設定の製品受入に数えない。設定前の復元台帳と取消時の所有、OSCの実部分writeの検証とは区別する。原記録は `.git/aidev-notification-fixtures/tui-scrollback-primary/mouse-setting-partial-probe.*`。
- Linuxの実ヘッダー `/usr/include/linux/ptrace.h` と製品のTTY fd/単一thread実行を直接確認し、所有する私設子だけのwrite入口停止を採用した（D9）。[Yamaの一次資料](https://www.kernel.org/doc/html/latest/admin-guide/LSM/Yama.html)に沿い、global設定を変えず親子の範囲で計測する。
- 共有計測helperは、旧入力が描画中にreadされた場合とTTYに残る場合の各々について、通常のFIONREAD2回と模擬早期readyの1回を持つ独立子で4条件を観測した。全条件で旧read+残量の計数、新入力の一度の投入、detachと受信bytesが一致した。これは計測の対照であり、Soda本体のReturnFence受入には加算しない。原記録は `.git/aidev-notification-fixtures/tui-scrollback-primary/trace-helper-probe-r1/` と同名のlog/exit/command/tool。
