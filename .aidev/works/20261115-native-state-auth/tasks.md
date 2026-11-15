# タスク: native認証状態

## 方針 / 順序
root直列でT1 value/actor/consumerをatomic置換、T2専用oracle削除/release/docs/依存audit、T3test/review/local着地。authだけに限定しdomainは次workへ。旧shimを残してcompileを保つ案は採らない。各taskをlocal commit、途中push無し。

## リスク / 点検
format/secret/hash/epoch/世代型を全consumerへ反映する。reset/Logout通知lease、受理済意図、Receiver fence、snapshot/save順、取消/failed latchを壊さない。新規missing stateと旧shape救済を区別。旧goldenをnative受入に残さず、通常機能の正負試験へ置換する。

## テスト方針
native schema/version/重複/unknown/secret/保存非漏洩・Cookie正負、lifecycle全取消経路/native再初期化/TTL/queue。T1は状態/認証/所有のtaskcheck、T2 doc/test導線はcross、fresh final必須。回帰があればfix-only負対照とraw/exact復旧。全体testは変更に必要な範囲だけ、外部committed production auth smoke。旧Node一致試験はしない。

## タスク
- [x] T1: native auth値・actor・全consumerを直接置換する
      対象: server Cargo/src/auth/*.rs、tests/auth_values.rs/auth_lifecycle.rs/common、旧auth_service.rs削除、workspace Cargo/lock
      依存: なし
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（schema/canonicalSecret/SHA/UUID/clock/失効/全所有）、scoped/native正負/取消試験、不要crypto依存削除、local commit
- [ ] T2: 旧専用比較基盤を削除しnative導線・資料を同期する
      対象: tools/compat/auth/capture.mjs/oracle.json削除、server/examples/auth_smoke.rs、scripts/smoke、.aidev/config.yml、docs/server-auth.md、親tasks/progress、現work evidence、必要な.gitattributes
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: root旧symbol/deps/consumer不在audit、適切なfmt/clippy/default/release/checks、cross/final、local commit。product修正ならT1点検へ戻す
- [ ] T3: 外部native smoke・fresh review・local着地（test/review工程）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: cross/production native smoke/fresh final/修正再review、親T1は部分更新だけ、次domain cleanupへ続ける
