# タスク: 現在Rust SDKと実peer

## 方針 / split判定 / 順序
Rustだけ約18–22product filesの不可分leafをT1→T2→T3→T4の段階commitで進める。Node SDKは低結合で単独deliver可能なので別workへ分け、subtaskを作らない（D2）。rootが実装/一次source、独立contextが点検。各task local commit、途中push/PRなし、local deliver後もNode SDK等を継続。

## リスク / 不変条件
方向別default4MiB/明示SDK8MiBを混同しない。Some(null)/None、SDKcloseとhost処理取消を分ける。Queued CAS成立だけが未送信証明。slotはCommand/Pending/response owner、writerはbyteだけ。未poll responseとlate replyにも所有を残す。eventのpane置換/required overflowとdata/transport終了を区別。blocking stdinを内部へ隠さず、Linux実pipeとflags/ctor失敗を確認。新しい権限/旧wire/旧readerを作らない。

## 検証 / 点検方針
T1–T3はprotocol/状態/所有/OS IOの重要taskでtaskcheck。T4は実例/試験/docs/smokeをcrossへ、productの所有/権限修正が発生した場合はT4も重要点検。全cross/fresh finalと必要な修正再review。修正は保護1点のactual build負対照→source bytes/SHA厳密復元→再build正対照、負対照中は他edit/build/test/reviewerを重ねない。
codec変更はprotocol unit/現在consumer静的検証を一度。各task scoped unit/実IO/peer、正式testはcommitted外部独立targetでSDKの新smokeと関連現在consumerを検証。既存Node runtimeは実peerで確認。検証範囲/skipを明記し、全体suiteを理由なく二重実行しない。OS/正式性能の未受入はnative親へ。

## チェックリスト
- [ ] T1: sharedJSONの方向別上限とSDK wire/framerを実装する
  対象: research A1/A2/A3/A4/A5、design「wireとcodec」、architecture protocol/lib/codec、crates/protocol/src/json.rs/tests/native_json.rs、Cargo workspace/lock、新crates/extension-sdkのCargo/lib/codecとunit
  依存: なし
  AC: AC1, AC2, AC5, AC7
  点検: 重要taskcheck。default4MiB exact/overを維持、host producer>4MiB→SDK parseの8MiB境界、hello v1/current shape、UUID/metadata、Some(null)/欠落/error、UTF8分割/CRLF/blank/途中EOF/oversize/duplicate/不正。SDKに別JSON parser/旧adapterを作らず、現在consumer compile/clippy/fmtを確認。
- [ ] T2: generic async SDKの固定owner・call・event・終了を実装する
  対象: research A5、design「Public API」「固定owner」「EOF」、architecture call/ownership表/cleanup、新SDK runtime/client/events modulesとunit/duplex試験
  依存: T1
  AC: AC1, AC2, AC3, AC5, AC7
  点検: 重要taskcheck。8slots/8MiB byte/未poll結果、partialwrite/QueuedCancel競合、Future drop/期限/late reply/未知ID、slow write中のread/deadline、event pane置換/overflow/排出/terminal、EOF/close/panic cleanupと実IOjoin、Debug非漏洩。周期idle pollを置かない。
- [ ] T3: Linux stdio adapterと取消・flags・資源を結線する
  対象: research A5のTokio一次資料、design/Linux stdio、architecture stdio、SDKstdio module、nix/tokio必要featuresと実pipe試験
  依存: T2
  AC: AC2, AC3, AC5, AC7
  点検: 重要taskcheck。safe OwnedFd/AsyncFd、nonblock/readiness/partial write/逆圧、constructor失敗とflags復元、stdio singleton、停止中read取消/実join、非Linux explicit Unsupported。SDK自身のunsafe raw FD移譲やblocking threadを作らない。
- [ ] T4: 実Rust拡張例・製品結合・手順と恒久smokeを仕上げる
  対象: research A6/A7、design「実例/検証」、SDK example、crates/server/tests SDK integration（新規）、scripts/smoke_sdk.py（新規）/scripts/smoke/.aidev/config.yml、docs/extension-sdk.md（新規）、work内external driver/test-result/walkthrough、native親T7/progress（deliver時）
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  点検: 実例/tests/docs/configだけはcross、重要product修正ならtaskcheck追加。実hello/features/panes/unsupported/event、user/projectの実登録・承認/失効、normal restart/stop、stdinを開いたままSDKの明示close後にpeerが終了することを実OSで確認。--sdkを恒久追加し既存18を維持。旧Node peer regression、committed外部smoke、全8AC/fresh final/strict verify/local deliver後に次のNode SDKへ継続。
