# タスク: opt-in Linux PTY

## 実装方針
modelとtest-only OS所有核→公開有界IO/supervisorへactivate→実PTY matrix/smoke→監査/文書/全体検証→外部smoke/最終review。FD/unsafe/pre_execを先に狭く点検し、IO/終了の共同compileは同taskにまとめる。小〜中規模adapterで不可分な契約があり、subtask層は増やさず検証可能な通常task local commitに分ける。root直列、一次照合root、点検のみ委譲。

## 作業順序と依存関係
下の依存に従う。T1では公開Pty APIはまだ出さず所有核をtest-onlyで点検、T2で製品へactivateする。

## リスク / 留意点
FD漏れ/CLOEXECとpre_exec signal状態、native tty/geometry、partial/EAGAIN/queue permit/pause/取消/counters、EOFとleader寿命の混同、WNOWAITと最終signal→reap、runtime drop/期限/残出力。原典/registry照合はroot限定。Node/Python/Vue/finite terminalは変更せず、今回起こしたfixture PID/groupだけを操作する。

## テスト方針
基本PTY probeのTTY/session/group/raw/geometry/exitをproduction graphで再実証。bounded queue/counter drop/ready/pause/cancel/deadline unit tests、実子の大量output・非読取・WINCH・normal/signal/TERM無視・fd close・通常同group子孫・FD継承/失敗cleanupを検査する。重要T1/T2はtaskcheck、test/smokeのみT3と文書/既存checksだけT4はcross/final。実装修正が生じたらT2の全不変条件を再点検。負対照は変更箇所だけを外し再build/狙ったruntime failure→exact bytes/hash復旧→positive。全体fmt/clippy/test/default/releaseは製品差分後に1回、外部committed14smoke、fresh独立review/修正再reviewを必須にする。

## タスク
- [x] T1: model/依存とtest-only Linux所有核
      対象: Cargo.toml/Cargo.lock、crates/pty/Cargo.toml、src/{lib.rs,model.rs}、src/linux/owned.rs（新、test-only入口）、model/owned内unit tests、現work依存監査。research A1/A2、architecture owned Prepared/GroupGuard
      依存: なし
      AC: AC1, AC3, AC4, AC5
      点検: taskcheck（FD/unsafe/pre_exec/geometry/env/PID所有/失敗経路）、root原典・依存audit、defaultとallfeatures unit、local commit。公開handleとIOはまだ無し
- [x] T2: owned核をactivateし有界IO/終了/公開APIを結線
      対象: crates/pty/src/{lib.rs,unsupported.rs}、linux/{mod.rs,owned.rs,io.rs,supervisor.rs}、model.rs必要report/API境界、各module内unit/基本実子tests。research A1–A3、architecture全図
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
      点検: taskcheck（全所有/queue/EOF/partial/pause/cancel/counter/stop/drain/Drop/default unsupported）、基本実PTYとunit、local commit
- [x] T3: 実PTY matrix・負対照・release smoke入口
      対象: crates/pty/tests/linux.rs、fixtures/pty/child.py、crates/pty/examples/pty_smoke.rs、scripts/smoke、.aidev/config.yml（--pty追加）、必要unit test補完、現work raw。research A4
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5
      点検: test/smokeのみcross/final、root実子・負対照確認。もし製品修正を要したらT2へ戻し独立点検、local commit
- [x] T4: 依存/unsafe監査と全体検証・段階受入台帳
      対象: docs/pty.md（新）、docs/terminal-core.mdの参照、docs/migration/progress.md、AGENTS.md、親tasksT3、現work evidence/test-result、全workspace checks。research A5
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
      点検: root一次hash/依存license/lock/MSRV/unsafe/fixturePID確認、文書/検証だけcross/final。親T3未完了/unsupportedとlive制約を維持、local commit
- [ ] T5: 外部smoke/最終review/local着地（test/review工程で消化）
      対象: 現work test-result/review/metrics/state、外部committed detached worktree
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 自前製品差分無し、fresh最終reviewと必要修正再review、task単位local commit履歴維持/途中push無し、次未完了workへ継続
