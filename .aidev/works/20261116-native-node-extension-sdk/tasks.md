# タスク: Node.js拡張SDK

## 実装方針 / split判定
約16–21product filesの不可分Node SDK leaf。JSON/wire→generic所有→stdio/作者型→実serverの順でtask local commit。前Rust SDKと業務package/servicesは独立workのまま、subtask化しない。rootが実装/一次照合、独立contextは点検。T5は正式test/review/deliverで消化し、coding承認時は未チェックで残す（D3）。

## リスク / 留意点
標準JSONの厳密値と旧JS正規化を混同しない。4/8MiBの方向差、BigInt/finite Number/負のゼロ/Unicode、None-nullを守る。Node Promise resolve後はcaller所有、8Pending/8MiB writer/event32・8MiBをSDK保持上限とし実heap保証と呼ばない。write callback/drain/close・queued取消・tombstone・earliest timer・stdio claimを終端まで所有し、pauseやfake closeでFD解放を主張しない。固定diagnosticsだけで秘密/任意reasonを漏らさない。

## テスト / 点検方針
T1–T3はprotocol/状態/所有の重要taskcheck。T4の実例/tests/docs/configはcrossへ集約、product重要修正が出れば該当taskを再点検。全coding後のcross/fresh finalを省かず、修正は一保護actual build負対照→元bytes/SHA厳密復元→正対照/再点検。負対照中は他edit/build/reviewerを重ねない。Node24/26で実行し、実stdio/OS pipe・native現在producer・realserver/WSgrantとRust SDK併存を検証。外部committed worktree/別targetの全20smokeと関連scoped試験を正式testへ。source不変のUI unitや全体testを理由なく二重実行しない。

## チェックリスト
- [ ] T1: Node packageとstrict JSON/current wire/framerを実装する
  対象: research A1/A2/A4/A6、architecture error/json/wire、新packages/extension-sdk/package.json・src/error.mjs/json.mjs/wire.mjs/index.mjs・index.d.tsの実装済型部分、tests/codec.test.mjs、crates/extension-host/examples/node_sdk_codec.rs（新規）とCargo.tomlのexample登録
  依存: なし
  AC: AC1, AC2, AC5, AC7
  点検: 重要taskcheck。current host producer/parse_requestとの値往復、4/8MiB exact/over、重複/UTF8/BOM/surrogate/depth/nodes/部分EOF、u64/i64/f64/負のゼロ/欠落-null、任意getter/toJSON拒否とredacted errorをNode24/26で確認。未実装API stubを公開しない。
- [ ] T2: generic Sessionの要求/event/期限/cleanupを結線する
  対象: research A3/A4、design要求・終了、architecture owner表、packages/extension-sdk/src/session.mjs（新規）/index.mjs/index.d.ts・tests/session.test.mjs（新規）
  依存: T1
  AC: AC1, AC2, AC3, AC5, AC7
  点検: 重要taskcheck。8Pending/8MiB送信、1active writer/callback+drain、Queued Abort/期限とWriting Unknown、tombstone/late/unknown/duplicate、read/deadline独立、1timer/immediate、event置換/overflow/排出、generic actualclose/異常/5秒観測後もIOowner保持。既知count/nullと固定reason、Promiseへの値移譲を検証。
- [ ] T3: stdio占有/解除と公開型・実Node例を仕上げる
  対象: research A4/A6、architecture stdio/session strategy、packages/extension-sdk/src/stdio.mjs（新規）/index.mjs/index.d.ts、examples/observer.mjs（新規）、tests/stdio.test.mjs/types.test.mts（新規）、scripts/smoke_node_sdk.py（新規）
  依存: T2
  AC: AC1, AC2, AC3, AC5, AC7, AC8
  点検: 重要taskcheck。Linux FIFO/socket型/実pipe、process共通claim・ctor失敗解除後の再試行・成功後再作成不可、pause/next turn/public unrefとactive writer終端、listener/timer/claim cleanup、stdin開放前の自発終了、slow stdout/ShutdownIncomplete、非Linux Unsupported。Node24/26とTS型を確認。
- [ ] T4: 実server/Rust併存と作者手順・恒久smokeを追加する
  対象: research A5/A7、crates/server/tests/node_extension_sdk.rs（新規）/extension_common/mod.rs（参照）、Rust observer（参照）、scripts/smoke/.aidev/config.yml、docs/node-extension-sdk.md（新規）/extensions-host.md、work内external driver（新規）
  依存: T1, T2, T3
  AC: AC4, AC6, AC7, AC8
  点検: tests/docs/実例/configのみはcross、重要product修正ならtaskcheck。real Node/Rust SDKを現在登録しhello/features/panes/unsupported/通知/停止/通常restart、有効・無効、project実画面grant承認/新digest/失効とroot限定を検証。--node-sdk恒久追加で既存19を維持。外部driverと作者手順に全体未完了/Node版/OS制約を明記。
- [ ] T5: 正式test/fresh final/local deliverと親進捗同期を行う（test/review/deliver工程で消化）
  対象: 全T1–T4成果物、work test-result/review/walkthrough/verify記録、docs/migration/progress.mdとnative親T7
  依存: T4
  AC: AC7, AC8
  点検: 実装差分を作らない正式検証/工程記録のtask。coding時のtaskcheck数へ加えず、全cross後にcommitted外部20smoke・必要scoped検証とfresh final、修正はcoding→test→reviewで再点検。verify strict/local commitまで消化し、直ちにpackage/services等の次workへ継続。push/PRは親全完了後。
