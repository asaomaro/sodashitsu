# 検証記録

## T1
- SDK codec 6、protocol 14の計20件通過（t1-test.txt）。現在hostのrequest parser/reply producerとの往復、8MiB−1受信境界/default4MiB維持、None/null、redacted diagnostics、UTF8/CRLF/EOF/poison/depth/nodesを確認。
- workspace all-targets clippyはtest-support無しで既存server extension_runtime.rs:11のDuration unusedに失敗（t1-clippy.txt、HEADにも同importが存在）。製品検証のtest-support付きworkspace all-targetsは通過（t1-clippy-supported.txt）。fmt check通過。
- defaultを最大8MiBへ誤変更する単一変異をactual cargo testで再buildし、input_and_output_exact_and_over_budgetsが失敗（t1-negative-default.txt）。元bytesを復元しSHA256 `2aa53b2895c5de5ecb311d10bb56a6256b922446154f608deea68d4f7984449d`一致、再build正対照通過（t1-positive-default.txt）。
- runtime/stdio/実製品peerはT2以降、まだ未検証。

## T2
- private unit2、runtime integration13、codec6の計21通過（t2-test.txt）。out-of-order/None-null、未poll完了8枠、writing timeout/late reply/drop tombstone、queued timeout/drop、partial write中read/期限、8MiB送受信/event budgets、pane置換、required overflow排出→fault1回、unknown/duplicate reply、途中EOF/hello順、constructor取消、IO panic/cleanup取消後の実joinを確認。
- 初回のclose試験はtokio splitのWriteHalfをdropするだけではpeerをhalf-closeしないというfixture誤り（t2-test-first.txt）。実shutdownへ訂正し成功。SDKのIOは両ownerの実drop後にEOFを確認。
- third試験でcloseとCommand処理の競合により閉writerをBusyと誤分類（t2-test-third.txt）。try_sendのClosedをClosedBeforeSendへ区別、deterministic private testを追加。
- close-race / ready-slotの単一保護を戻すactual再build負対照はいずれも失敗（t2-negative-*.txt）、元source bytes/SHA256 `5195a7fbc1170a1b2d257eea42e53da0f659b675fc221785b1720bffeb40466b`へ厳密復元し、再build正対照通過（t2-positive-*.txt）。clippy全SDK targets / fmt通過。
- GNU Linux stdio/実hostとのpeerはまだT3/T4。generic callerはcancel-safe transportとIO/time有効Tokio runtimeを供給する条件。

## T3
- GNU Linux actual pipe/private singleton tests5、clippy全SDK targets、fmt通過（t3-test/clippy/fmt.txt）。read pending→ready、write逆圧→再開、constructor不適切FD失敗、constructor取消/成功close後の両flags復元、元FDの利用継続、alias/claimを確認。
- 初期個別flags復元のalias live writer問題を実buildで再現（t3-negative-early-restore.txt）。共有ownerへ修正後、同じ早期復元だけを戻したactual build負対照も失敗（t3-negative-shared-restore.txt）。元source bytes/SHA256 `e5173e4b1a3cb3b772112cfafd0aed368a8d406fa2f23fb0d7a5c954628bc2f6`一致へ復元・再build正対照通過（t3-positive-shared-restore.txt）。
- 非Linux helperは明示Unsupportedで実機受入未実施。process stdio自体の成功/永久singleton/開いたstdinのままprocess終了はT4実exampleで確認する。

## T4 coding確認
- real SDK observerをbuildし、stdioを開いたまま実process終了/permanent singletonを確認（t4-build-observer.txt/t4-stdio-smoke.txt）。実サーバSDK2試験でuser pane通知/restart/実画面による無効→有効/通常server restart、project実画面承認/root限定通知/新digestで停止と再承認/失効を確認（t4-server-sdk.txt）。
- 初回はtestのrestartを永続変更のkindへ誤って入れて400（t4-server-sdk-first.txt）。現在APIでrestartは専用endpointであり、fixtureを正しいendpointへ訂正。製品にaliasを足していない。
- root release --sdk（SDK26試験+実stdio+製品2試験）成功（t4-sdk-smoke.txt、user有効/無効追加前のinitial release）。workspace all-targets/test-support clippyとfmt通過。正式testではcommit済み外部worktreeの全19smokeで最終版を確認する。
- T4追加の有効/無効試験と実stdio probeの最小環境指定はtestのみの補強で、fresh finalはこれらも含む最終差分を対象とする。
