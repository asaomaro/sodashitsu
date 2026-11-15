# タスク: native session domain

## 実装方針 / 順序
root直列、T1でtyped model/wire/validation/consumer試験・exampleをatomic置換し旧専用oracleも削除。T2でproduction入口と資料/依存auditを同期。T3はtest/review/deliver工程で消化する。小規模・単一crateなのでsubtask化しない。各taskでlocal commit、途中pushなし。

## リスク / 留意点
型付きbuilderは未検証、SessionDocumentのnew/parseが正典。Option missingとnullを区別、enum unknown/重複も拒否。ID全体一意性/葉集合/所属を一箇所で検査し、snapshotも不変公開に限定。数値をJSへ丸めない。NUL/bytes/深さ/個数とpublic typed入力も検証。旧source比較fixtureやAPI shimを残さない。現在省いたサービス固有保存は親feature workへ明示。

## テスト方針
native新規/empty/UUID/複数workspace/group/split/zoom/focus/Unicode/整数時刻/roundtripの正例。型/unknown/version/duplicate/missing/参照/配置/ratio/上限の負例。T1重要taskcheck、T2 doc/test導線はcrossにまとめる。必要なfix-only負対照、cross/fresh final必須。workspace checkはcompiler整合、旧oracle一致を現行受入にしない。committed外部auth+domain production smoke。

## タスク
- [x] T1: 旧SessionFile境界をnative typed snapshotへ直接置換する
      対象: crates/domain Cargo.toml/src/lib.rs、schema.rs/scalars.rs削除、新規model.rs/validate.rs、tests/session.rs、examples/session_smoke.rs、scripts/smokeの旧fixture引数、tools/compat/session/capture.mjs/oracle.json削除 / research A1–A4
      依存: なし
      AC: AC1, AC2, AC3
      点検: schema/Option/UUID/参照/上限のtaskcheck、native正負試験、local commit。旧consumer exampleも同時に直接更新
- [ ] T2: native release入口・資料・依存と親進捗を同期する
      対象: scripts/smoke --session、.aidev/config.yml、docs/session-domain.md、docs/migration/progress.md、native親tasks、Cargo.lock、現work証跡 / research A2/A3/A5
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: root旧symbol/consumer不在audit、fmt/clippy/workspace check/release、cross、local commit
- [ ] T3: 外部smoke・fresh final・local着地を完了する（test/review/deliver工程）
      対象: 現work test-result/review/state/metrics、外部committed worktree、親T1の完了記録
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: auth+domain production起動確認、独立最終review/修正再review、次protocol/extension cleanupへ継続
