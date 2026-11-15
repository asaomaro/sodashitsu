# 点検記録

## 文書点検
Tasks R1: 指摘0件。子のscope凍結、順序/対象/ACと検証入力を独立点検。

## タスク点検ログ
T1 R1: 指摘0件。same-fenceのtarget捕捉/epoch・folder・root再検査、control/prune条件、Filesのshared poolとwrite pendingを独立点検。private model4件+公開model10件、all-target/all-feature extensionhost/server clippyとfmt成功。clippy初回のcollapsible_ifはlet-chainへ整理し成功。Registration条件variantは次T2でconsumerを接続し、一時dead-code属性を外す。
T2 R1: 指摘0件。無publish/無初期化readとbinding再確認、実screen接続を要求するwrite入口、既存単一ticket/settlement、対象だけisolate/同値no-op/Add、捕捉rootへの固定と実保存からの再読込を独立点検。lib35+files9+model10+registration5+runtime19=78件、all-target/all-feature extensionhost/server clippy/fmt成功。trusted core adapterのfixtureと実WS/session検証を区別し、後者はT3/T4へ残す。
T3 R1: 指摘0件。bounded Descriptor/旧Controlの同一shape、shared capacity/TTL・session/domain分離、queue permit後のjournal予約、dequeue/effect ownerの実grant検査、known rejectionとStarting未知、read無publishとdrainを独立点検。owner/journal17件、server+sodactl all-target/all-feature clippy/fmt成功。無publishの保護1点だけの負対照で指定assert失敗・source bytes/SHA厳密復元・再build正対照成功。HTTP producer/result入口の一時deadcode属性は次T4で外す。
