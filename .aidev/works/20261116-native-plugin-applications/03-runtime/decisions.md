# 決定記録

## D1: 凍結runtime sliceを七実装taskと正式確認へ分解
- 決定: pure API値→actual context/catalog/grants→owned journal/deadline→Hub構成admission/保存report→typed call/result→router/lifecycle→認証HTTPの順。最小限のconsumer追従はproducer taskでも行い、T6/T7が全結線を完成する。未提供method/eventを広告しない。全7taskは状態/権限/protocolの重要taskcheck、local commit。T8はtest/reviewで消化してcoding/check件数へ含めない。
- 理由: current Doc/版とactual Registry/context/Grant/Journalは同じ実ownerで照合する必要があり、既存displayやordinary topologyへ任意成功を足すだけでは成立しない。01/02 producerを直接consumeし、shadow永続台帳/legacy reader/JS quirksを追加しない。
- 影響: 子の実NDJSON peer/API単独結線と、親のactualSDK/CLI/servedVue全結合は分ける。旧repo/稼働server/stateへ書かずprivate fixtureだけ。途中push/PR無し。
