# 決定記録

## D1: 凍結runtime sliceを七実装taskと正式確認へ分解
- 決定: pure API値→actual context/catalog/grants→owned journal/deadline→Hub構成admission/保存report→typed call/result→router/lifecycle→認証HTTPの順。最小限のconsumer追従はproducer taskでも行い、T6/T7が全結線を完成する。未提供method/eventを広告しない。全7taskは状態/権限/protocolの重要taskcheck、local commit。T8はtest/reviewで消化してcoding/check件数へ含めない。
- 理由: current Doc/版とactual Registry/context/Grant/Journalは同じ実ownerで照合する必要があり、既存displayやordinary topologyへ任意成功を足すだけでは成立しない。01/02 producerを直接consumeし、shadow永続台帳/legacy reader/JS quirksを追加しない。
- 影響: 子の実NDJSON peer/API単独結線と、親のactualSDK/CLI/servedVue全結合は分ける。旧repo/稼働server/stateへ書かずprivate fixtureだけ。途中push/PR無し。

## D2: UI構成とsemantic対象のstrict pure値を分ける
- 決定: ConfigRequestはoperation UUID/期待SourceRevision(1..2^53-1)/7種類の変更を保持する。create/add/moveだけに現在selection(key/run/digest)を要求し、remove/close/projectは現在対象を保持する。現在宣言/実grant/期待版の最終照合はruntime ownerの仕事。SourceRevisionやparsed Selectionをadmission tokenにしない。
- 対象: semantic Selectorはkind(workspace/tab/pane)/canonical UUID prefix(4..36)/required nullable instance_id。full nil/uppercase/不正ハイフンを拒否し、曖昧さと現在scope解決はT2以降。Callerがowner key/runをcall targetへ注入しない。
- 値: CallRequestはcall UUID/Selector/公開名/64KiB params、外側70KiB/depth9/nodes4128。構成16KiB/depth8/nodes512。JsonText/PublicOperationはauthor resultとinput schemaをJSON文字列として保持し、外側JSONのNumberに変えずu64を保つ。JSONschemaを実行/評価しない。progress/effectの実意味はT3 journalが定義する。
- 検証: 9新unit＋2新compilefail、既存込み35unique pass。6single-policy negativesで指定FAILED/実rebuild/exact SHA復元→再35pass、clippy全target -Dwarnings/workspacealltarget/fmt成功。追加探索0。
