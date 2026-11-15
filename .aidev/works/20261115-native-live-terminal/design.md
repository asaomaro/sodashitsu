# 仕様: 継続native端末

## 概要 / 設計方針
LiveSessionをprivate Session storageの上に構築し、同一kernel/parser/event/Viewを共有する。finite Sessionの累計journal/checkpointは通常診断機能として維持し、liveは非journal helperだけ使う。liveの入力はbytesで、累計出力量に依存する停止やretainを作らない。実PTYのquery/resize/停止をproduction library結合probeで確認し、次にserver actorへ進む。

## 依拠する既存の事実
research F1–F6のactual source。terminal/lib.rs Sessionとprivate Config.size、events.rs State、view.rs View、owned cell.rs push_zerowidth/term::Handler::input、event.rs Event、vte ansi Processor/StdSyncHandler、pty linux::Pty/currentfixture。新LiveSessionだけ未実装。現行finiteとPTY所有核の保証は保持。

## 対象範囲
terminal新live.rs/helper/EventSink、owned cell/term/event、live正負試験、PTY未使用capability3producer/fixture/実結合example、smoke/docs/親T5。通常2task、約15file。HTTP/domain mutationは次sliceで直接結線し互換shimを作らない。

## インターフェース / データ構造
- LiveConfig{cols,rows,scrollback,allocated_cells,max_chunk_bytes}。既定132x43/history5000/cells2M/chunk8192。chunk1..65536、cell/geometry/historyは既存Config validation（history<=10000、辺1..4096、内部幅>=2、visible<=1M、cells<=48M）を共有。
- LiveSession::new(config,context,role) -> Result、feed(&[u8])->Result、resize(cols,rows)/update_context、view/metadata/dimensions/response_role/take_responses/is_poisoned/reset。SessionをDerefで公開せずcheckpoint/journal操作を見せない。private storageのoperations/inputbytesは常時空/0。
- next_deadline()->Option<std::time::Instant> とflush_expired(now)->Result<bool>。ownerがdeadlineを駆動し、期限到達でProcessor.stop_syncを呼ぶ。非同期task/clockをlibrary内で起動しない。feedは入力admission後に現在時刻でflushしてからadvance、idleはownerのtickで150ms同期更新を反映する。
- ErrorにChunkBudgetを追加（oversize admission、無変更）。partial resource/response overflowは既存Poisoned、resetまで全mutationを拒否。resetは初期寸法/context/roleで作り直す。
- Cell::push_zerowidthはbool成功へ変更、同cell上限64charでfalse（無変更）を返す。Term::inputはfalseをEvent::ResourceLimitで通知、EventSinkはstickyPoisonedへ。通常有限Sessionにもこのnative資源制約を適用。Cell16byte/Arc COW/Row所有は変更しない。

## 振る舞い / 有界性
chunk64KiBまで、inputjournal無し、grid/history admission、同期buffer2MiB、OSC64KiB/16fields、DCS16ASCII、タイトル4KiB/stack32/keyboardstack32、combining64/cell、response64KiB/1024件、projection8MiB。hyperlinkはOSC上限内でcell/テンプレートから参照、合計は有限だが実RSS hardcapではない。nativeUTF8/parserをchunk間保持、不正UTF8をchunkごとに別strへ変換しない。Ownerだけqueryqueue、Replicaはqueueoverflowもしないがcell resourceoverflowは両方を止める。

resize/contextの検証/適用をprivate helperへ共通化。finiteはadmission→journal追加→apply、liveはhealthy→validation→applyでjournalを持たない。既定same/no-opは従来の無操作。観測はborrowed/有界copy。

## 実PTY結合 / 異常系
独立Python childはrawTTYでUnicode/invalidbytes/queryを送り、唯一のowner応答をstdinから読み、resize後のDSR/geometryと最終EOF/exitを確認。fixtureは試験のみの依存。Rust exampleがread→feed→take_responses→try_write（Fullは有限retry/deadlineで所有し、落とさない）と明示resize、期限tickを駆動。累計output/operations負荷はlibrary単体で64MiB超/100万超、journal空/有限history/queueを観測。実PTYをpauseして逆圧→resume、stop/drain/observer→完全report/全FD不変も確認。元repo/liveには接続しない。

PTY capabilitiesのfd_adoption/live_handoffをlib/model/unsupportedと現在docs/exampleから直接削除。通常rawbyteやTERM名を旧compatと混同しない。unsupported OSは正常handleを返さないまま。旧field alias/readerなし。

## ドメイン固有の考慮
唯一のquery ownerと入力受付/未送信データの所有を維持。実PTY lease/停止核は変更しない。これは親T5の最初の継続core、server/HTTP/domain mutation/再接続を完了扱いしない。正式性能/画像/clipboard/IME全対応/OS実機は後続。

## 受け入れ基準との対応
- AC1: 手製反復bytes/100万超feedとresize/context入力で累計64MiB超を通し、privatejournal空とhistory/queue境界を確認。
- AC2: 手製UTF8/VT列の全分割・不正bytes・metadata/query/context/resize/alternateを入力にnative表示/OwnerReplicaを照合。finite既存35試験を実行。
- AC3: ownedPython fixture/新規PTY/portなしを入力に実query応答/Unicode/resize/同期期限/stop/FDをreleaseprobeで確認。
- AC4: 削除したcapability producerとunsupportedOS試験、全consumer compiler/clippy/fmtを入力に旧宣言不在を確認。
- AC5: current差分を重要taskcheck/cross/fresh final、committed外部smoke、localcommit/docs/親T5未完了記録で着地。rootの一次source照合、必要な不具合はfix-only負対照。
