# 決定記録

## D1: native current streamを直接結線
- 背景: 40e91acでREST workspace/PTY操作と保存・通常restartが着地、継続WSと復元snapshotが必要。
- 決定: native状態を復元するsnapshot/順序/購読とrun境界を作り、旧Nodeや旧wireのreaderを追加しない。現HTTP visibletextは部分観測として区別する。
- 理由: 新規Rust利用者の日常接続に必要であり、初回移行や旧xterm byte再現ではない。実際のFrame sourceではOutput/Inputはraw bytesでSnapshotだけUTF8。未読sourceの推測でwireを決めずresearchで確定する。
- 影響: producer-consumerを同時更新、画像等の親featureは別受入、scopeを超えれば適切なsliceに分ける。正常なclient/PTYを遅いclientで無期限停止させない。

## D2: 解析はserver一つ、購読はsemantic render状態
research F2の実測によりvisible ANSI+raw followupは不採用。native parserをserverに残し、両buffer/historyのcompact rowと入力mode/palette/cursor/metadataをsnapshot/差分で送る。clientはapp VTを再解析せず描画adapterを使う。Vue自体は維持しT6でcurrent clientを直接作る。全output journal/旧serializer/旧quirkは作らない。内部row cache stampはopaque輸送参照でworkspace/pane等のentity IDではない。正式性能は未測定で、lazy/共有/有界化を先に実装し親T11で評価する。人間ゲートなしの既承認autonomous内の実装判断。

## D3: current描画試験で確認したnative前提
初回render試験8件中3件が失敗。CSI 2 Jのnormal.lines[0]は保存されたhistoryでありvisible rowではないためhistory offsetを明示した。mouse UTF8/SGRはkernelで相互排他なので最後のSGRのみを期待する。row token長は内部idの桁数で変わるためglobal budget解放再試行には256bytes余裕を与え、旧snapshot保持中のadmission拒否と最終drop後の成功を検証する。これらは試験の誤前提を修正しproductionを緩めない。追加照合でNativeConfig::kitty_keyboardが既定falseと判明したためcurrent frontendへ報告できる通常機能として明示trueへ設定し実入力の31flagsを試験する。旧版quirk/互換readerではない。

## D4: 大きな可視textとは独立のcurrent status照会
HTTP text観測は512KiB超で413となるため、その場合もrunを取得して再接続できるようGET /api/v1/panes/{id}/statusを追加する。同じSlot ownerを照会する有界status/run/exitでterminal textをコピーしない。通常current APIであり旧schema fallbackではない。T2既存large-screen試験に413後のstatus/run成功を追加する。

## D5: application commit ACKで遅いclientも有界化
TCP受信が速くJS描画だけ遅いclientも扱うため、paneごと最大1 transactionを送信しcommit後のpane_ackを待つ。ACKは同pane/run/sequenceの完全一致のみ、3秒で1013切断、duplicate/stale/futureは1008。ACK待ちはwatchの最新1個へcoalesceし、次の解析・他のclientを止めない。ACKは通常20 query/秒とは別で、最大8購読×30fpsの送信済transactionによって有限。consumer2種を同時更新する。

## D6: peer Closeの応答はlibrary queueをflush
最初のrelease TLS smokeでclose待機がEOFとなった。新しい独立実通信試験でもResetWithoutClosingHandshakeを再現した。rootが固定依存tungstenite 0.29.0 protocol::do_close/writeとaxum 0.8.9 Sink::poll_flushを直読し、peer Close後に2個目のCloseをsendするとSendAfterClosingとなり、libraryがqueuedしたreplyをflushすべきと確認。close専用1秒flushで修正、fix-only枝削除→再build101→exact bytes/SHA復元→再build0のrawをresearch/negative-close-flush.txt等に記録。idle sync配信hookも同じfix-only正負/復元をresearch/negative-idle-sync.txt等に記録。稼働processや実stateは未使用。

## D7: T3後半をtest/review工程で受入
T3の実装/追加検証は完了しcross0。committed外部smokeはtest工程、fresh finalはreview工程の仕事なので、T3を未チェックのままcodingを承認して両工程へ進む。tasks_doneはその時点のチェック済み2。T3チェックは両方完了後にrootが更新する。未実装の置き去りではなく工程間の所有分担。leaf後は親T5同期→Vueへ継続する。

## D8: leaf着地と親T5完了
product commitsはbc067d3/b23dad3/afe9fb2。外部committed HEAD afe9fb2、15入口成功、config exact bytes/SHA復元、126unique成功、fresh final R1ゼロ。親T5を完了へ同期しT6へ進む。userの途中push/PR禁止がaidev通常終端に優先するためlocal branch履歴のまま着地し、全親task最後までpushしない。人間reviewは未実施、正式性能/OS/全Vue等は未受入。分岐feature/rust-migration-implementationを維持しsquash/rebaseなし。tracker noneのためissue照合は対象外。
