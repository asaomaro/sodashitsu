# Native machine core

`Profile` / `Catalog` / `ChangeRequest` は現native形式の入口。unknown/duplicate JSON、非canonical/nil UUID、SSH option/remote shell文字列の混入を拒否する。remote directoryは絶対pathのJSONデータで、remote commandへ結合しない。旧Node形式のreader/alias/移行機能は無い。

`wire::{Decoder,Encoder}` は36byte SDB1 header、方向sequence、有限payloadとstrict `Control`。decoderは1回に1frame分まで受け、invalid/partial EOFでpoisonする。bootstrap ConnectとAttachはseq1を置換する。`ResumeToken`はhostの256bit entropyから作るSSH内部専用capabilityで、Debug/Serializeや一般Cookieへの変換は無い。token/Control/Frameをログへ出さない。

`Flow` はactual streamのbyte accountingであって認証やOS所有ではない。hostは実Auth/CallerGrant、registry/profile/current peer/realm/physical pinを照合してから使う。16 active channel、各方向64KiB byte ring、data16KiB、one in-flight data write。`take_data`のDataWriteをwriterが保持し、`data_written`/`data_failed`を実write終了後に呼ぶ。peer WINDOWがwriter通知より早く届いても、実write完了前にcreditを返さない。`read`はactual downstreamのread bufferへ渡す時だけ呼び、その累計でWINDOWを返す。receiveだけでは返さない。

writerはControlQueueを先に選び、wire Encoderで送信直前にglobal sequenceを付ける。ControlQueueは128件/512KiBにin-flightを含める。queued/frame/adapter/physical IOはhost groupが実終結まで所有し、future dropでsettledとしない。dataはround-robinでchannelごと最大16KiB。

Closeは`begin_close`で未送信分を破棄し、physical writerが開始直前に`start_close`、実write後に`close_written`を呼ぶ。early Closedは保持するが、開始したCloseのwrite完了/対応ACK、peer CloseへのACK、actual stream/job settlementが揃うまでslotを返さない。同時Closeも同じ。HalfCloseはqueued dataを実送信した後、writerが`start_half_close`→actual write→`half_close_written`で記録し、response方向を残す。開始済みwriteはpeer Close/host abortと競合しても実完了を記録し、完了までslotを返さない。local Closeに先行してpeerが物理送信済みのDataは、元credit内で捨てるだけで追加creditを出さない。

Openの受付前にhostが拒否するときは`remember_rejected`でUUIDだけを記憶し、相関したdefinitive Errorを返す。要求側は実Errorを照合して`open_rejected`を呼び、actual stream/job settlementまで枠を保持する。存在しないstreamのClose/Closedを捏造せず、Open済みchannelはこの経路で終えない。取消と受付済みOpenedが交差したときはactual acknowledgementを記録するがclosingを解除しない。要求側が既にCloseを送っていれば、拒否Error後もその実write/Closedを待つ。未受付側も実Closeを受けた場合だけ`close_rejected`で一度だけClosedを返し、未作成のjob完了を捏造しない。

UUID tombstoneは物理link寿命内4096件/64KiB（UUID）＋512bytes（未受付Closeの位）まで保持し、古いUUIDを忘れて再利用しない。上限時はhostがlinkを閉じる。別link/scopeへold job/inputを再送しない。

`Book` はhost actual owner verifierをkeyに、runtime/operation/intentを15分の窓で保持する（全体64/owner8）。observe/cancelでTTLを延ばさない。IDを無限に記憶するat-most-once台帳ではない。期限切れは再送せずcatalogを再読し、必要なら利用者の明示確認で新IDを使う。old runtime IDは受付前に拒否する。terminal statusでも実resource settlement前はreapしない。cancelはintentであり保存の巻戻しではない。known replaced effectは後の取消/logoutで消さず、hostが現在catalogへpublishする。保存不明/cleanup不完全はunknownで閉じる。Bookのowner bytesや状態遷移だけからactual grant/IO完了を作ってはならない。

恒久確認は `./scripts/smoke --machine-core`。pure契約testsとprivate actual codec processを実行する。SSH接続、bridge OS/auth、二server、HTTP/WS、Vue/CLI全結線は後続の子と親統合で検証し、このcrateだけでmachine対応済みとはしない。
