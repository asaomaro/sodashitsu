# タスク: server auth service

## 実装方針
root直列で原典corpus→基礎crypto/data/cookie→owned actor→release/docsへ進む。原典/外部crypto source照合はrootだけ、独立doccheck/taskcheck/cross/fresh finalだけ委譲する。親T6の独立auth境界で、HTTP/WS/実state IOは後続。product約25file以内の一貫したsubsystemで、このworkの中にさらにsubtask階層は作らない。各taskをlocal commitする。

## 作業順序と依存関係
T1→T2→T3→T4→T5。T2は公開基礎だけをscopedで検証可能にし、T3でports/operation/actorを結ぶ。上流docsで変えた明示予算/日時差はroot evidenceへ同期する。

## リスク / 留意点
reset受理とload/遅延save/先行issue、複数reset、失敗/取消で復活する旧version、落ちたticketの保存意図、queue/crypto permitsの早期解放、未知logout保存、live順/byte上限、無効時刻の黙示延命、Cookie trim/percent/同名の先勝ち、秘密をDebug/panic/errorへ含めること。actor異常終了はfail-closed、storage永久停止を成功/失敗確定と誤報しない。

## テスト方針
source ASTから39scenario106step/cookie38/crypto6以上、AuthFile shape/時刻差/ISO epoch/prune/duplicate/restartを固定。T2はcrypto/型/JSON/Cookie/秘密/permitをtaskcheck、T3は全所有/rotation/storage/取消/timeout/reply/shutdownをtaskcheck。新機能のsource比較でありfix-only負対照の対象ではない。回帰修正が発生したら継承条項の負対照を掛ける。crossはT1〜T4、全体fmt/clippy/test/default/release1回、committed外部16smoke、fresh final/修正再review。runtimeやstorage契約上の穴はtest-resultに明記。

## タスク
- [x] T1: 原典契約とdummy corpusを固定する
      対象: tools/compat/auth/capture.mjs/oracle.json、現work source-audit/research/decisions
      依存: なし
      AC: AC1, AC2, AC4
      点検: fixtureのみcross/final、root source/hash/crypto archive/Node明示parameter比較、local commit
- [ ] T2: auth value/secret/crypto/Cookie基礎を実装する
      対象: Cargo.toml/Cargo.lock、crates/server/Cargo.toml/src/lib.rs、src/auth/{mod,data,secret,error,crypto,cookies}.rs、tests/auth_values.rs
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（schema/bounds/Node hex/hash/ct比較/permit/ISO/UnicodeCookie/secret）、scoped tests/clippy、local commit
- [ ] T3: 認証actor・同期確認・失効/保存の所有を実装する
      対象: crates/server/src/auth/{mod,ports,model,state,operation,worker}.rs、tests/{auth_service,auth_lifecycle}.rsとcommon、test-support providers、現work evidence
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（reset admission/load/oldsave/crypto/version/失敗/取消/timeout/drain/guard/sink/全所有）、全source traceとbarrier実試験、local commit
- [ ] T4: release入口・文書/台帳・workspace検証を同期する
      対象: crates/server/examples/auth_smoke.rs、scripts/smokeとsmoke_auth helper、.aidev/config.yml、docs/server-auth.md、AGENTS.md、docs/migration/progress.md、親tasks T6、現work evidence
      依存: T3
      AC: AC1, AC2, AC3, AC4
      点検: test/docのみcross/final。製品の所有/crypto修正ならT2/T3へ戻す。workspace checks、local commit
- [ ] T5: 外部16smoke・fresh最終review・local着地（test/review工程）
      対象: 現work test-result/review/metrics/state/walkthrough、committed外部worktree
      依存: T4
      AC: AC1, AC2, AC3, AC4
      点検: cross/外部smoke/fresh final/修正再review、local履歴を維持し次server作業へ継続、途中push無し
