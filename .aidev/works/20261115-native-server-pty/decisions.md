# 決定記録

## D1: current serverへworkspace/PTY操作を直接結線
- 背景: readonly serverと継続core/実PTY probeが着地し、製品からの実shell操作が必要。
- 決定: 認証済みHTTPでcurrent domain作成/保存とPTY起動・入力・resize・状態取得・停止を提供。再起動後は保存paneと実processを区別し、明示startで同じUUIDの新規子を起こす。WS配信/sequenceとVueは直後slice。
- 理由: 旧プロセスの取込みや互換readerを作らず、日常のcurrent保存/再接続を成立させる。不可分な所有/保存/権限をroot直列で実装する。
- 影響: 親T5は本leafだけで完了にしない。shellはabsolute program path、argv拡張やagent serviceは親後続。user判断が必要な方針変更ではなく既存nativeモデルに沿った段階実装。

## D2: 現行モデルと明示startを使用
- 決定: schema1/Pane.shellをabsolute program pathとして使いargv解釈や新旧schema bridgeを作らない。restart後はconfigured/not_running、明示startで同じUUIDの新規子を起こす。HTTP terminalはvisible text閲覧、streamの色/sequence/full snapshotは次slice。
- 理由: 旧プロセスを取り込まず、現在のRustモデルで実際のshell操作と通常保存を先に成立させる。read snapshotを完全なstream復元と偽装しない。
- 影響: public input202はqueue受理、Fullは429。64slot/32intent/2spawnとglobal10s drainを維持し、unknown停止を成功にしない。

## D3: 返却前に独立lease observerを所有
- 決定: blocking callbackで新規PTYを得た直後、files leaseとExitObserverを持つ独立futureを起動してからStartedを返す。caller/actor取消でresultが捨てられてもPTY.stopとobserverがchild/leaseをsettleする。
- 理由: callbackへのfiles captureだけでは返却後cancelで回収より先にleaseが落ちる。既存process取込みではなく新規processの通常所有。
- 影響: cold/abort/起動待ちの実試験を追加。T1はcore/RESTを不可分結線し未使用public facade/dead_code抑制を避け、T2はtest/docに分ける。

## D4: runtime writerを待合せ可能な直列gateにする
- 背景: WriterGate::startはWriteBusyでfail-fastし、StateFiles.workはそれをglobalfaultにする。auth/domainを独立actorから並列接続すると通常操作で故障する。
- 決定: runtime StateFilesだけasync mutexを共用し、owned guardをblocking callbackへcaptureして開始IOの完了まで保持。pool2は拡大せず、persist/extensionsのWriterGate自体は変更しない。
- 影響: T1の保存/取消/並行回帰で確認。これはresearch A3アンカーの実物読解で得た事実で、旧互換処理ではない。

## D5: cold owner試験はchild回収とIO完全drainを区別
- 初回private unitはPty/output consumerをcold dropしてもio_drained=trueと期待し2件失敗した。consumer喪失では出力完全drainは保証されず、productionはShutdownIncompleteとして正しく非成功にしていた。
- 試験をchild reaped/非timeout/group signal成功とlease settlement、owner lossの非成功に修正。productionのcomplete判定は弱めない。raw t1-initial-owner-tests.txtを保持。通常HTTP caller取消はHub intentをdropしないため別の実HTTP保存試験で確認する。

## D6: 不完全な子回収でslot/namespaceを再利用しない
- 未回収/observer喪失では独立lease observerをruntime終了まで保持し、public callerからabort出来ない。owner finishはleader回収不明を直ちに非成功へし、Hubはglobalfault、失敗したslot handleを除去して新規startを許可しない。child回収済みでもoutput consumer喪失のdrain不完全は成功判定を弱めない。
- Control/readは公平selectとし、継続outputで入力・snapshotを飢餓させない。既知のchild閉鎖後のqueryは既知取消として扱う。raw/typed既存機能への直結で旧reader/兼用処理なし。
