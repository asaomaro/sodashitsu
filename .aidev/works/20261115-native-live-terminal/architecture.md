# 構造: 継続端末と実PTY

## アーキテクチャ概要
```mermaid
flowchart LR
 PTY[新規所有PTY] --> Bytes[bounded byte chunk]
 Bytes --> Live[LiveSession 非journal入口]
 Finite[finite Session journal入口] --> Core[private apply helpers]
 Live --> Core
 Core --> Kernel[native parser/kernel/grid/EventSink]
 Kernel --> View[borrowed View / bounded projection]
 Kernel --> Owner[Owner response queue]
 Owner --> PTY
 Clock[owner deadline/tick] --> Live
```
## コンポーネント / interface
- live.rs: LiveConfig（chunk/geometry/cell/history）、LiveSession{session:Session,max_chunk_bytes}。Sessionはprivate storage、Derefなし、journal入口を呼ばない。feed rawbytes/resize/context/view/metadata/responses/reset/role/healthとnext_deadline/flush_expiredを公開。
- lib.rs: finite Sessionは累計journalとcheckpointを維持。apply_context/apply_resizeをprivate helperへ抽出し、finiteは既存admission後、liveはnative validation後に共用。advance_inputのbyte核を共通化。live storageのjournalは空のArc、acceptedinput0で固定、過去入力を保持しない。
- owned cell.rs: push_zerowidth→bool、64char/cell上限、超過時無変更。term::input→Event::ResourceLimit→EventSink→stickyPoisoned。cell16byte/Arc COW/row所有は維持。finiteにも同じnative上限を適用。
- VTE Processorは変更せず、同期期限はlive.next_deadlineでownerへ、flush_expiredがstop_syncで反映。timer taskをlibraryへ持ち込まない。
- new examples/live_pty_smoke.rs とfixtures/pty/live_terminal.py: 本番PTYとLiveSessionを駆動する検証owner。Pythonはfixtureのみ。queryresponseにFullが出ても内容を破棄せず期限付きで再送し、read/stop/drain/observerを完了させる。
- pty Capabilitiesの未使用fd_adoption/live_handoffと全currentproducerを削除。PTY既存IO/所有/終了核は変更しない。

## 処理 / 所有
bytechunkをadmission→必要な期限flush→同一parserへfeed→EventSink→nativeview。oversizeはstate無変更、解析中のresourceoverflowはpartialPoisonedとしてresetまで拒否。query queueを取った後のbytes所有はPTY ownerへ移る。Replicaはquery queueを使用しない。実PTY停止はread drainとExitReportを観測し、完全回収の条件を検査してからruntime終了。元稼働PTYやNodeからの引継ぎは無い。

## 設計判断
同一storageとhelperを共有し重複kernel/全面refactorを避ける。finite replayは通常診断用であり旧互換readerではない。継続coreでは累計入力による停止/retainを作らず、cell/parser/queue/chunkで有限化する。64combiningは文字数resource上限であり既存Nodeとの挙動一致を目的としない。正式RSS/PSSは後続。

## tasksへの申し送り
T1 live API/kernel動的payload上限/重要試験とtaskcheck→T2未使用capability宣言の全producer削除/実PTYprobe/production smoke/docs。T2は宣言削除と試験/docだけなので個別点検なし、全体cross/fresh finalで点検。両task localcommit。committed外部smokeを通し親T5は未完了として次server mutationへ。
