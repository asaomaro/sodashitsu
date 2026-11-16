# レビューガイド: Node拡張SDK

Node拡張作者が現在のRustホストへ接続するpure ESM SDK。通常Node実行は維持し、Rust SDK/hostの製品ロジックや管理権限は変更しない。配布package/業務services/全体移行は後続。

1. `src/json.mjs`→`wire.mjs`: 方向別4/8MiB、標準JSONの厳密値/大整数/負のゼロ/Unicode・duplicate・getter/Proxy拒否。試験専用native producer/parse_requestとの実往復で照合。
2. `src/session.mjs`: Q→Writingは実write直前、送信前取消だけ回収、Writing/Sent取消はID tombstone。8Pendingとwriter8MiBは別owner、replyが先でもbyteをcallback/drainまで保持。earliest timer/reader/pumpは各1予約。
3. EOF/faultはeventを排出、explicit closeだけ破棄。closing開始時のPending snapshotを保存し、actual IO cleanup後だけclosedを通知。5秒のclose観測timeoutはownerを破棄しない。
4. `src/stdio.mjs`: Linux public Socket/FIFO、process共通claim、hello失敗後実解除まで再試行不可/成功後永久。pause→次turn→unref、writer callback/drainとerror turnまで保持し、FDcloseとは呼ばない。generic destroy/actualcloseとはstrategyで分離。
5. `tests/`と`node_extension_sdk.rs`: Node24/26のactual process/stdout逆圧/EPIPE、型/実observer、実WSgrant/承認/root/digest/失効、Rust SDKとの同時稼働。恒久smoke20本目を追加し既存19本を保持。

NodeのPromise resolve後の値はcaller所有で、Rustの未poll Future保持を模倣しない。予算はSDK encoded保持でありVM heap/PSSではない。GNU Linux pipe以外のstdioはUnsupported、他OSの製品実機と正式資源比較は未検証。単一保護の負対照・厳密復元、taskcheck/cross/外部smoke/最終独立reviewの結果はtest-result.md/review.mdを参照。
