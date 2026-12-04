# テスト結果: 対話担当の起動・観測23種

## coding中の限定確認

base main `31b77512`、T1実装中の差分あり。rootが実UID・私有HOME/tmp/XDGと既存release targetを使用。immutable receipt/logは `.git/aidev-notification-fixtures/local-work-inspection-primary/interactive-providers-*`。

- `interactive-providers-t1-check-v1`: exit101、59.747秒。固定TS表とRustの23種識別子/実行名の一致をrootで確認。`cargo check --release --locked -p sodashitsu-protocol --no-default-features --lib` PASS。影響するserver/CLI/TUIの `cargo check --release --locked ... --tests` はReplyのtyped engineへの渡し忘れ1件で停止。実行test caseはまだ0。

## 失敗の証跡（修正前）

```
error[E0308]: mismatched types
   --> crates/server/src/runtime/ws/agent_keys.rs:171:25
    |
171 |                 engine: engine.as_str(),
    |                         ^^^^^^^^^^^^^^^ expected `Kind`, found `&str`
    |
help: try removing the method call
    |
171 -                 engine: engine.as_str(),
171 +                 engine: engine,
    |

For more information about this error, try `rustc --explain E0308`.
warning: `sodashitsu-server` (lib) generated 5 warnings
error: could not compile `sodashitsu-server` (lib) due to 1 previous error; 5 warnings emitted
warning: build failed, waiting for other jobs to finish...
warning: `sodashitsu-server` (lib test) generated 4 warnings (4 duplicates)
error: could not compile `sodashitsu-server` (lib test) due to 1 previous error; 4 warnings emitted
```

## 受入条件

T1の実装・限定確認中であり、全12ACを未受入。T2のprocess/manifestとT3の通常Web/TUI・正式結合は未実装。

## 起動確認（smoke）

未実行。全タスクのコミット後に外部worktreeの固定候補で行う。

## 未検証の穴

現在の限定試験、タスク点検、通常クライアント正式結合、独立最終とstrictは未完了。

## T1 限定確認完了

- `interactive-providers-t1-check-v2`: exit0、49.852秒。23種と固定TS表の一致、server/CLI/TUIのtestsを含む型検査PASS。既に通過したno-json検査は再実行していない。
- `interactive-providers-t1-tests-v1`: exit0、378.941秒。protocol8、tasks15、CLI10、TUI1、server18、計52件PASS、failed0、ignored0。既存起動・命名・グラフの所有と継続を含む。
- `cargo fmt -- --check` と `git diff --check`: PASS。T1独立点検R1指摘0。T1のみ完了。T2/T3と正式結合・全AC受入は未完了。
