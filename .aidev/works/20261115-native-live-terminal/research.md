# 調査: 継続端末

## 問い / root actual source確認
有限Sessionのjournalから独立した継続入力、全動的保持量、byte境界、PTY所有、旧引継ぎ宣言。

## 判明した事実
- F1: crates/terminal/src/lib.rs Sessionのwriteはstr/累計入力/Arc<Vec<Operation>>、update_context/resizeもjournalへ追加、checkpointは初期状態から全accepted操作を再生。liveへ上限だけ撤去するとretainが増え続ける。healthy/Config.size/term/parser/EventSinkとview.rs Viewは同じSession状態で使える。private非journal apply helperを共通化し、liveはjournalへ一度も書かないwrapperとすればkernelを複製しない。
- F2: owned third_party/vte/src/ansi.rs Processor::advanceは&[u8]でUTF8/parser状態を保持する。OSC64KiB/16項目、DCS16ASCIIkey、intermediate2、params配列は有界。同期更新bufferは0x20_0000(2MiB)、期限150msをStdSyncHandlerのdeadlineで外部ownerが観測し、Processor::stop_syncでflushする。current有限facadeは時計を駆動しないため、liveでは明示tick入口が必要。
- F3: third_party/alacritty_terminal/src/term/cell.rs Cell::push_zerowidthは同cellに無制限Vec<char>追加で、累計入力上限を外すとgrid上限だけでは保持量が有限にならない。term/mod.rs Handler::inputが唯一のproduction呼出し。cell capとEvent::ResourceLimit→EventSink poisonを追加すればperchunk部分更新を成功扱いしない。owned Cell16byte/Arc COWは変えない。hyperlinkはOSC有界、titleは4KiB/stack32、keyboard stack32、gridはadmission有界。
- F4: events.rs はResponses64KiB/1024件/overflowsticky、Replicaは応答をenqueueしない。metadataはtitle/progress/cwd有界。view.rsはborrowed viewとowned projection8MiB上限。context/resizeは同kernel/EventSinkへ直接反映できる。
- F5: crates/pty/src/linux/mod.rs Pty::spawn/try_write/read/resize/pause/resume/stop/exit_observerが正常所有を提供。chunk8192/queue32で逆圧、packet guardで未送信量を所有、supervisorはcancel後も停止/回収を行う。crates/pty/tests/commonとfixtures/pty/child.pyに実fixture・FD検証がある。PTY核の変更不要。
- F6: pty Capabilitiesのfd_adoption/live_handoffはlib.rs/model.rs/unsupported.rsの常にfalseな宣言だけで、実装/consumerは無い。直接削除可能。docs/pty.mdとsmoke文言に同語があり現行説明を更新する。TERM=xterm-256colorは通常の端末名、削除対象ではない。

## 実装アンカー
A1 terminal/src/lib.rs Session write/update_context/resize/healthy/private config、new live.rs、view.rs View/Session::view、events.rs State::event。
A2 third_party/alacritty_terminal/src/term/cell.rs push_zerowidth、term/mod.rs Handler::input、event.rs Event/Debug、existing compact-cell ownership tests。
A3 pty/src/{lib,model,unsupported}.rs Capabilities、examples/pty_smoke.rs、docs/pty.md。
A4 terminal/tests/native_engine/session/response_role、new tests/live.rs、new examples/live_pty_smoke.rs、new fixtures/pty/live_terminal.py、Cargo dev dependencies、scripts/smoke/既存--terminal、docs/terminal-core.md/親T5progress。

## 実現性 / 注意
新ネット依存/外部仕様変更なし。rootはowned kernel/parser/実PTY APIを直接確認。unsafeを足さない。live wrapperにDeref/checkpoint/exportは与えずfinite APIの予算保証を維持。raw bytesをstr lossifyせずnativeparserへ渡す。同期updateの時計をglobal/background taskへ隠さずownerのdeadline/tickにする。数十file以内。元repo/live不変更、formal performanceは別。

## designへの申し送り
継続LiveConfigはchunk/grid/historyのみ、累計journal保持なし。owner/replicaとpartialPoisonedを明示。同cell64追加charで上限、overflowはResourceLimit poison。実PTY queryを戻すownerのloopとresize/stop/FDをreleaseprobeで確認。次workでこれをserver actorへ直結。
