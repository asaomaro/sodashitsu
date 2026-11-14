# タスク: 共通persist

## 方針 / 順序 / 分割
operation→same-fd file→atomic single owner→lockとatomic結線→smoke/docs→全体検証の直列。共同の型/ownerを小さく積む単一workで、domain schemaは別workに残す。T1–T4は状態/安全のため独立taskcheck後local commit、T5のfixture/docsはcross/finalへ集約。T6はtest/review工程で消化する製品差分なし。全タスクはaidev、途中pushせず履歴保持し、deliver後はconfig-approval T4へ戻る。

## テスト方針 / リスク
実file/子processは自前tempのみ。並行actorのgateを使いcancel前後/commit前後を決定的に観測し、後続commit防止の負対照を残す。Context/handleをworker外へ持ち出さないcompile-failも確認。OS/local FS以外の未検証とfsync無しを明記し、runtime終了/abortを過剰に保証しない。

- [x] T1: persist crate/固定error/OperationPool/Context/Outcome/WriterGate
      対象: workspace Cargo.toml/Cargo.lock、crates/persist/Cargo.toml/src/{lib,error,operation}.rs、operation private tests/doctests。research A1/A3/F5、architecture worker/phase契約。
      依存: なし
      AC: AC2, AC3
      点検: 独立taskcheck（非同期/取消/slot/busy/effect）、local commit
- [x] T2: same-fd bounded read/metadata/canonical parentとidentity
      対象: crates/persist/src/file.rsとLinux内部、Cargo.toml（io/nix/getrandom）、tests/files.rs/tests/common/mod.rs。research A2/A3/F2/F3。
      依存: T1
      AC: AC1, AC2
      点検: 独立taskcheck（file/owner/mode/size/差替/上限）、local commit
- [x] T3: private temp/atomic replaceとcancel/commit結果
      対象: crates/persist/src/atomic.rsとLinux内部、operationのprivate commit/effect/cleanup tracker、tests/atomic.rs。research A2/F1/F4、原典atomicTimeoutProbe。
      依存: T2
      AC: AC2, AC3
      点検: 独立taskcheck（確定/取消/cleanup/identity）、local commit
- [x] T4: lock lease/flock/stale/atomicへの対応lease検査
      対象: crates/persist/src/lock.rsとLinux内部、atomic.rs、tests/locks.rs、src/bin/fixture.rs、Cargo.toml（test-support fixture）。research A2/F6/F7。
      依存: T3
      AC: AC3, AC4
      点検: 独立taskcheck（所有/同時更新/別process/stale/cleanup）、local commit
- [x] T5: release persistence_smokeと公開契約/制約の文書
      対象: crates/persist/examples/persistence_smoke.rs/Cargo.toml、operation private tests（開始前closure破棄の追加検証）、scripts/smoke/.aidev/config.yml、AGENTS.md/README.md/docs/compat.md/docs/migration/progress.md。research A4/A5。
      依存: T4
      AC: AC5
      点検: cross/finalへ集約、targeted smoke後local commit
- [ ] T6: 全体検証/独立review/着地（test/review工程で消化）
      対象: 現work test-result/review/evidence、fmt/clippy/allfeatures tests/default+release/外部worktree全smoke、dependency/source pin、config-approvalへのcontract引継ぎ記録。
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 自前製品差分なし。cross/最終review後deliverし、未完了config-approvalへ戻る
