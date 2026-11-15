# 調査: native端末の継続配信と再接続

## 調査の問い
- Q1: 可視文字/ANSI snapshotからraw出力の解析を正しく再開できるか。
- Q2: 現行coreの状態・履歴と費用をどう観測するか。
- Q3: 現行producer/consumerと購読・取消境界はどこか。

## 判明した事実
- F1: Frame::Output/Inputはraw bytes、SnapshotだけUTF8。根拠 crates/protocol/src/lib.rs Frame/encode_output/encode_snapshot。
- F2: 等しい可視projectionにも異なるREP前文字が残る。research/parser_probe.rsの実行で同じCSI 3 b後のprojectionが相違。rawはresearch/parser-probe.txt。根拠 third_party/vte/src/ansi.rs ProcessorState::preceding_charとCSI b。分割UTF8もserver parserに保持される。
- F3: native同期更新はprocessorのbuffer/deadlineに保持され、LiveSession::flush_expired/finish_inputでcommitする。可視cellだけのsnapshotにはpending parserを含まない。根拠 crates/terminal/src/live.rs、third_party/vte/src/ansi.rs SyncState。
- F4: 両gridと全historyをborrowできるがprojectionは可視cellごとのStringコピーで8MiB制限。根拠 crates/terminal/src/view.rs BufferView/View::projection。rowはVec<Cell>を所有しrow単位swap、現在はedit revisionなし。根拠 third_party/alacritty_terminal/src/grid/row.rs Row、grid/storage.rs Storage::swap。
- F5: cursor/色・属性・hyperlink・wrap・modeはTerm/gridに存在する。palette overrideとcursor styleはTerm::colors/cursor_style、kitty keyboardを含むmodeはTermMode。根拠 term/mod.rs、term/cell.rs、crates/terminal/src/view.rs。native flag数値をwireとして固定しない。
- F6: 現行WSはstate_readだけ。ClientLeaseは認証/失効/停止を所有、socket send3秒/idle60秒、32接続。根拠 crates/server/src/runtime/ws.rs、lifecycle.rs Clients/ClientLease。
- F7: PTY ownerは唯一のLiveSessionを所有しserialized controls/PTY/deadlineをselectする。Hubは同UUIDのrunをstartごとに更新、認証済accepted jobを完了まで所有。根拠 runtime/panes/owner.rs run、hub.rs Slot/State。
- F8: 参照Vue/TUIはraw outputをxtermへ流しsnapshotでRIS+ANSIを流す。Unicode11 addon、画像/clipboard/IME等は別consumerがある。根拠 frozen packages/web/src/term/TerminalRegistry.ts onOutput/onSnapshotとEmbeddedTerminal.vue、packages/tui/src/term/PaneTerminal.ts。これは機能調査だけで旧wire・quirkを継承しない。

## 影響範囲
terminal borrowed state/row ownership、current render型、server owner/hub/ws/http/fences、protocol/current CLI/smoke/tests/docs。Vueの描画adapterは次親T6で直接変更する。

## 実現性 / リスク
可視ANSIとraw followupだけではF2の状態を一意復元しない。serverの一つのparserで処理し、観測者にはnative確定描画状態をsnapshot/差分で送ればpending UTF8/VTを複製する必要がない。これはdesign案で未実装。全履歴の毎回cellコピーは避ける必要がある。画像full parityと正式性能は未受入。

## 実装アンカー
- A1: third_party/alacritty_terminal/src/grid/row.rs Row/全mutable access — row cache識別の起点。
- A2: crates/terminal/src/view.rs BufferView、src/live.rs LiveSession — semantic state observation。
- A3: crates/server/src/runtime/panes/owner.rs Control/run — atomic snapshot/publishと唯一のquery owner。
- A4: crates/server/src/runtime/panes/hub.rs Slot/State、panes/mod.rs Operation — UUID/runとaccepted intent。
- A5: crates/server/src/runtime/ws.rs run、lifecycle.rs ClientLease、http.rs — 認証/期限/切断とcurrent API。
- A6: crates/protocol/src/lib.rs、scripts/smoke、server/tests — current wireと実通信受入。

## 実装時の注意
rowのclone/mutation/reset/resize/swapのすべてがcache整合に関係する。Row stampは内部cacheキーでdomain entity UUIDではない。sync未commit時は確定viewだけを配信し後で同じserver processorが続行する。slice内では画像/TUI/Vueを完成扱いしない。稼働環境は変更しない。

## designへの申し送り
semantic snapshot/差分を採用候補とし、bounds・世代・slowreaderを確定する。旧ANSI snapshot/raw parsing方式の複製は不採用候補。rootがソースを直読しprobeした。外部APIの新規採用はなく、調査をsubagentへ委譲していない。
