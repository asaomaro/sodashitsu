# タスク: 拡張流量制御

## 順序 / 分割 / 検証
既存W2a前段の単一小規模work。同期rate→outbox→実process smokeを直列実装しsubtask化しない。生成fixtureは大きいが製品moduleは小さい。各実装タスクでtargeted testと独立taskcheck後にlocal commitする。work最終review後の修正は追加commit、履歴を書き換えない。全体テストは最後に1回（必要な差し戻しだけ再実行）。途中pushはしない。T3のtest/docs中心差分はcrossと最終reviewへまとめる。

- [x] T1: rate buckets/定数とoracleテスト、利用者の継続/commit指示を永続記録
      対象: crates/extension-host/src/flow/{mod,rate}.rs、src/lib.rs、tests/flow_rate.rs、新fixture、現work capture-flow.mjs、AGENTS.md、全体work decisions.md。research A1,A2,A4。
      依存: なし
      AC: AC1, AC4
      点検: 独立taskcheck（公開rate規則）→local commit
- [x] T2: bounded outbox、coalesce/破棄通知と所有権、process定数alias
      対象: crates/extension-host/src/flow/outbox.rs、flow/mod.rs、process/mod.rs、tests/flow_outbox.rs。research A1,A3,F4,F5,F6。
      依存: T1
      AC: AC2, AC3
      点検: 独立taskcheck（queue/損失/上限）→local commit
- [x] T3: 実Node/native送信smokeと文書、cross
      対象: crates/extension-host/examples/flow_smoke.rs、Cargo.toml、scripts/smoke、scripts/smoke_process.py（既存を再利用）、.aidev/config.yml、README.md、AGENTS.md、docs/compat.md。research A3,A4。
      依存: T2
      AC: AC3, AC4
      点検: cross/独立最終reviewへ統合、targeted smoke後local commit
- [ ] T4: 全チェック/外部worktree smoke/独立review（test/review工程で消化）
      対象: 現work test-result.md/review.md、workspace checks、全体受入台帳。
      依存: T3
      AC: AC4
      点検: 自前の製品差分なし。deliver記録commit後、次workへ継続
