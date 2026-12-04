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

## T2 初回限定確認の失敗（修正前）

`interactive-providers-t2-tests-v1`: exit101、21.431秒。PTY23件PASS、観測67件PASS/1件FAIL。server型検査は前段の失敗により未実行。生ログ/receiptは共通のprivate evidenceディレクトリ。

```text
---- manifests::tests::added_profiles_recognize_explicit_idle_evidence stdout ----
assertion `left == right` failed: Amp
  left: None
 right: ScreenIdle
test result: FAILED. 67 passed; 1 failed; 0 ignored
```

rootが固定Amp定義を直読し、idle条件は画面行ではなく `osc_title` の文字列であることを確認。テストfixtureで同文字列を画面行へ入れていたことが原因。定義・本体の判定を変えずfixture入力先を訂正し、失敗したケースと未実行の型検査だけを再確認する。

## T2 限定確認完了

- `interactive-providers-t2-tests-v2`: exit0、56.645秒。失敗したmanifestの1件PASS、未実行だったserverのtestsを含むrelease型検査PASS。先に成功したPTY23件・観測67件は再実行していない。T2の合計は重複なし91件PASS（PTY23+観測68）、ignored0。
- rootによる固定参照との追加15manifestのbyte照合PASS、NOTICE/LICENSEの確認済み。global fmt/diff check PASS。
- 独立T2点検R1指摘0、Ampのfixture修正差分も追加点検指摘0。T1/T2合計143件PASS。T3の通常画面・正式結合と全AC受入は未完了。

## T3 限定確認と正式入口の準備

`interactive-providers-t3-checks-v1` はexit0、22.993秒。Web14件PASS（担当応答23種、named graph23種と報告3種の境界も同ファイルで確認）、Vue型検査と配信Webビルド、TUI release型検査PASS。要求に存在しなかったagent-graph.test.tsは対象件数へ加算していない。Web表示名とRustの23種ラベルもrootで一致確認。global fmt/diff check PASS。生成するQwen/Pi actorの構文も実行前にrootで確認した。

正式入口は `./scripts/smoke --interactive-agent-providers`。現在は準備のみで、実CLI/TTY/配信DOMの結合はコミット済み外部worktreeの固定配布組へ一回まとめる。TUIは既存の名前表示1箇所の変更で、単純な表示を写すテストを増やさず正式TTYで確認する。T1/T2のRust143件と今回Web14件、計157件が限定確認済み。

rootの実行前確認でTUIの22セル表示には実行状態・名前・長い表示名が収まらず種類を失うことを確認し、名前付き行を公開識別子→名前の順へ整理。`interactive-providers-t3-checks-v2` のTUI release型検査PASS、fmt/diff check PASS。Webは変更せず既成功14件を再実行していない。独立した修正差分の点検も指摘0。
