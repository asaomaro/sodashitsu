# 独立点検

## tasks R1
display_runtime_tasks_doccheck（別context、子tasksだけ）: CHECK: ok / FINDINGS: 0。CLI report済み。7taskの直列依存とproducer/実service/後続rendererの境界、T7のtest/review消化を確認。rootがT2のgrant表記を登録allowと明確化した（実ConnectionGrantはT3/T5/T6の画面側で検査する）。

## タスク点検ログ
- T1 R1 / display_source_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。現在Source/一度だけbinding/保存後同期scope/期待Arc/lock順・Host旧watch撤去・停止中保存所有/実fixture Busyを独立点検。82 unique/staticと5負対照の指定FAILED/exact SHA復元を確認。
- T2 R1 / display_broker_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。実Broker/Ports/owner/Target index・guard順とSource公開中fence・worker/回収/通知の寿命を独立点検。87 unique/static/minimalと5負対照の指定FAILED/exact復元を保存。send/view等はT3以降へ未実装のまま引継ぎ。

- T3 R1 / display_view_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。HEAD724c628からのT3差分を独立点検。物理lease/finite queue/整数data_json/最終Authority→Source→Model grant guard/弱参照・Dropと143 unique/static/minimal・7負対照を記録。HTTP/WS consumer/Prefsは予定どおりT4〜T6。

- [must][conv:-] settings.rs:439/462/489 IO poolのWorkerPanic/WorkerLostをFinished(_)で捨て、actual結果NoneでもFaultにしない。対応: T4 R1指摘受領、実blocking IO panicのbefore-fix失敗→boundary error保持とFault化を追加、R2へ再点検。

- [must][conv:-] settings.rs:448/466/476 T4 R2: 期限後BeforeRead panicはTimedOutでboundary resultが失われ、actual保管NoneをFaultへしない。対応: 実5秒超後panicのbefore-fix指定FAILEDを採取し、IO自身のunwind guardで異常を保管、結果欠落もFaultへする。T4 taskcheckは2ラウンド上限消化済み、追加taskcheckは作らずcross/正式reviewで判断する。

- T4 R1/R2 / display_preferences_taskcheck: 各CHECK: findings / FINDINGS: 1、合計must2。各CLI reportを修正前に記録。上記2指摘を直接修正しbefore-fix FAILED/最終10負対照/112 unique/static/minimalを保存。上限消化済みなので以後の独立判断はcross/正式reviewへ引継ぎ、T4 taskcheck通過とは扱わない。

- T5 R1 / display_http_taskcheck: CHECK: ok / FINDINGS: 0、CLI report済み。090448dからの現在HTTP/body/journal/actual終端Instant/deferred mailbox seamを独立点検。174 unique/static/minimalと11負対照を保存。T4上限後fixの独立な最終判断はcross/fresh reviewの予定を維持。

- T6 R1 / display_ws_taskcheck: CHECK: ok / FINDINGS: 0、CLI report済み。6eee46bからの実Socket接続/現在JSON・ACK期限/Slot Drop/旧購読/PTY窓を独立点検。201 unique/static/minimalと8負対照を保存。T4上限後fixの最終判断を次cross/正式reviewで確認する。

- [must][conv:-] body.rs:80 / screen.rs:64 / view_api.rs:129 cross R1: Bodyが受付時subscriptionを保持せず、同pane置換または解除→再登録後に新subscriptionで再認可され旧readが継続。対応: 実bodyのbefore-fix指定FAILEDを先に採取し、current guard内のsubscription一致を追加、actual Dropまでpermit保持は維持する。

- cross R1/R2 / display_runtime_cross: R1 CHECK: findings/FINDINGS: 1、R2 CHECK: ok/FINDINGS: 0。両CLI reportを修正前/読取直後に記録。旧bodyの購読再結合を受付UUID fenceで修正し、before-fix/一箇所負対照/156 current server+46 unchanged host/staticを保存。T4上限後の実結果保管と現在ticket/journal/終了所有も横断点検済み。

## 正式ラウンド 1
fresh context `display_runtime_final` が07e966f→e82c537の本子product差分と現在docsを全体点検。CHECK: ok / FINDINGS: 0。要件/価値/正確性/規約/保守性の5観点とslice境界、既修正の即時・期限後panic/実result保持/body購読fence、終了所有を確認した。外部一次資料照合や実装変更は委譲していない。

既知のtaskcheck must2とcross must1は前工程で修正し、生のbefore-fix/負対照と再点検を残した。これらを正式review指摘数へ二重加算しない。正式review累計はmust0/should0/nit0。

責務/依存/保存・権限・transportを横断する大きい差分なので、確定codeに対するwalkthrough.mdを作成した。未実装renderer/Vue/実SDK全結合は03/04/親へ残し、ここで全体ACを受入済みとしない。
