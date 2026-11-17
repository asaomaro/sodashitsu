# 子計画: owned OSと担当観測core

## 方針 / scope / 依存
親requirements/design/architectureを継承しscopeを再決定しない。対象は親T1/research A1,A2,A3のOS所有/有限snapshot/DTO/判定/Tracker。actual認証/Hub/runtime/API/Vue/正式性能/他OSの受入は親と後続兄弟へ残す。重要3taskはtaskcheck、恒久smoke/docs/tests-onlyはcross。Root一次照合/実装、private fixture、実変異/named failure/exact復元、各task local commit/途中push無し。全差分cross/fresh finalと修正再点検を行う。

## タスク
- [x] T1: strict観測schema/有限active screen/限定state規則を実装する
  点検: 公開protocol/状態判定/budgetのためtaskcheck。
  対象: 親research A2,A4、architecture core、crates/agent-observation/src/{lib,model,limits,screen,detect}.rs（新）、Cargo.toml/lock、terminal View
  依存: なし
  AC: AC3, AC4, AC5, AC7
  検証: strict fields/duplicate/UUID/version/enum/state-evidence/相関/期限/byte、actual LiveSession VT・Claude/Codex正負/引用/履歴/prompt/中断/auth/幅/combining/予算。規則表を残す。根拠不足unknownをmutation確認。
- [x] T2: owned PTYの有限前面proc観測を実装する
  点検: OS所有/IO/世代/安全のためtaskcheck。
  対象: 親research A1、architecture PTY、crates/pty/src/{lib,model,unsupported,linux/mod}.rs、linux/observation{.rs,/proc.rs,/tests.rs}（新）
  依存: T1
  AC: AC1, AC2, AC4, AC5, AC7
  検証: private actual PTY shell/job/root/前面復帰、pinしたproc、same PID exec/消失/別group/tty/session/ancestor/race/limits/期限/stop、unsupported。実任意PID入口無し/argv非公開/有限FD、実guard negatives。
- [x] T3: typed process候補からkind/担当UUID遷移を完成する
  点検: 実体状態/非再利用世代のためtaskcheck。
  対象: 親research A1,A3、architecture Tracker、crates/agent-observation/src/{tracker,process}.rs（新）、PTY sample integration tests
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: private native fixture/wrapper、最外担当/別job/曖昧/unknown、連続same identity UUID保持/前面交代/exec/失効/再起動clear/new UUID。state不明とprocess不明を区別、Serialize/Debugで生材料を漏らさない。
- [x] T4: core恒久smoke/文書/独立reviewを完成する
  点検: docs/tests/smoke-onlyはcross、fresh final必須。product guard修正が生じれば該当重要taskへ戻す。
  対象: 親research A6、scripts/smoke、.aidev/config.yml、docs/agent-observation.md（新）、01-core test-result/review
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: scoped check/fmt/tests、negative台帳、cross。committed別target恒久core smokeはtest、fresh finalとこのtaskのcheckはreviewで消化する（decisions D3）。coding承認時は未check。runtime/API/DOM未結合を明記し子review承認後02-runtimeへ自動前進。
