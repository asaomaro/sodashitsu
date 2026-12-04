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

## 開始時点の受入条件（履歴）

T1の実装・限定確認中であり、全12ACを未受入。T2のprocess/manifestとT3の通常Web/TUI・正式結合は未実装。

## 開始時点の起動確認（履歴）

未実行。全タスクのコミット後に外部worktreeの固定候補で行う。

## 開始時点の未検証項目（履歴）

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

## 正式結合 v1 の失敗（修正前）

対象committed外部WT `ef84e2bb`、candidate-v1。shipping-v1 exit0、156.991秒。正式v1はexit4、1.357秒。Clineの空画面が行間の改行だけで汎用working正規表現に一致した。固定manifestを変えず、可視文字のない画面領域を状態根拠から除く必要がある。修正前の生出力:

```text
smoke: 20261204-native-interactive-agent-providers
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --interactive-agent-providers
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/interactive_providers_formal.py", line 224, in <module>
    cli_cases(Path(directory))
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/interactive_providers_formal.py", line 80, in cli_cases
    assert value['agent']['state'] == 'unknown', (kind, value)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: ('cline', {'version': 1, 'workspace_id': 'c89cdf53-4a06-4239-b4c6-076c7638a87a', 'pane_id': '4703adad-6a1c-4063-8407-b9ca9d570a58', 'run_id': '5a357b62-ae0d-4c04-8492-1b4f64a6d408', 'observed_at': 1796417253205, 'expires_at': 1796417258205, 'status': 'observed', 'agent': {'id': '798cecf6-d881-4123-945c-89f45509f77e', 'kind': 'cline', 'state': 'working', 'evidence': 'screen_working'}})
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 空画面の回帰試験（修正前）

`interactive-providers-blank-screen-red-v1`: exit101、6.121秒。修正前の本体へ新しい実VT回帰試験だけを加えて失敗を確認。

```text
RUN test --release --locked -p sodashitsu-agent-observation --lib blank_visible_rows_are_not_cline_working_evidence
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-agent-observation v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-observation)
    Finished `release` profile [optimized] target(s) in 6.02s
     Running unittests src/lib.rs (target/release/build/sodashitsu-agent-observation/d38a26e422f023d8/out/sodashitsu_agent_observation-d38a26e422f023d8)

running 1 test
test detect::tests::blank_visible_rows_are_not_cline_working_evidence ... FAILED

failures:

---- detect::tests::blank_visible_rows_are_not_cline_working_evidence stdout ----

thread 'detect::tests::blank_visible_rows_are_not_cline_working_evidence' (3973824) panicked at crates/agent-observation/src/detect/tests.rs:619:5:
assertion `left == right` failed
  left: ScreenWorking
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    detect::tests::blank_visible_rows_are_not_cline_working_evidence

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 68 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-observation --lib`
```

空領域を可視の根拠から除く修正後、`interactive-providers-blank-screen-green-v1` はexit0。共有evaluatorの変更に対応する観測crate69件PASS、追加した回帰試験1件を含む。既成功ケースの単なる重複ではなく、共通判定の変更後の影響範囲を検証した。PTY/Web/CLIの無関係な単体試験は再実行していない。固定manifestは無改変、修正差分の独立点検は指摘0。

## 正式結合 v2 の失敗（修正前）

committed外部WT `10da0da5`、candidate-v2（shipping-v2 exit0、133.408秒）。正式v2はexit4、8.763秒。23種の直接実行像とunknown判定は通過。その後のfixtureが先行する23プロセスを残したまま同じQwen/Pi実行ファイルをunlinkして置換し、通常の一覧から削除済み実行像を再採取したため確認不能となった。CLIはunknown/unavailableのある一覧を成功と偽らず拒否する現契約。先行する専用プロセスを検証後に停止するfixtureの終了処理を足す。本体変更と配布物再ビルドは不要。

```text
smoke: 20261204-native-interactive-agent-providers
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --interactive-agent-providers
ok 23 private copied direct images: observed kind and unknown state
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/interactive_providers_formal.py", line 224, in <module>
    cli_cases(Path(directory))
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/interactive_providers_formal.py", line 130, in cli_cases
    rows = cli(url, cookie, 'list')['agents']
           ^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_cli_agent_names.py", line 26, in cli
    assert result.returncode == code, detail
           ^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: (1, '', '{"error":{"message":"agent observation unavailable","name":"AgentObservationUnavailable"}}\n')
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

正式v2の原因は前回のCline修正ではなくfixtureの実行像の寿命管理。rootは通常listの候補が停止済みrunを除外することもsourceで確認。修正したfixtureの構文確認・差分点検はPASS。本体のcrate/Web差分はないためcandidate-v2を再利用し、正式入口で残る利用操作を再確認する。

## 最終の検証結果

- 正式入口 `./scripts/smoke --interactive-agent-providers`。committed外部worktree HEAD `8a8bb5b5`、製品差分がないcandidate-v2（ビルドsource `10da0da5`、manifestでsoda/sodactl/Webを固定）。`interactive-providers-formal-v3`: exit0、37.739秒。
- Rustは重複なし144件（T1 52 + T2/修正後観測を含む92）、Web unit14件、正式5 group（23種direct像、Qwen/Pi CLI、名前表示TTY、グラフTTY、served DOM）の計163。回帰の赤1FAILは成功件数へ含めない。最終failed0、scope内skip0。
- 共有evaluator修正後の69件再検証を含む。無変更のWeb/CLI/PTYの単体試験を再度全面実行していない。T1 no-jsonの型検査、Web型検査/配信ビルド、server/TUIの型検査とfmt/diffも通過。
- 正式ログのpnpm事前依存検査には外部WTのnode_modules symlinkに関する既知の警告が出た。既存依存でPlaywrightは1件PASSし、tracked依存・lockfile・製品sourceの変更なしを正式runnerが確認。依存の更新は行っていない。

## 受け入れ基準ごとの判定

| AC | 判定と証拠 |
| --- | --- |
| AC1 | PASS。型/固定実行名23種、例外2種、strict要求とCLI/PATH試験。実BashからQwen/Piへ空白・引用・shell特殊文字を含むargvが一度だけ届いた。 |
| AC2 | PASS。T1の既存二段受領・対象/grant/所有の限定試験と既受入の起動経路を保持。正式Qwen/Piで両段のexpected/writtenを照合し、期限切れ後も再送なし。 |
| AC3 | PASS。全23種のowned実PTY直接像を識別、空画面unknown。有限runtime/titleの正負例、追加15profileとQwen30行/予算/通常24行。正式Qwen idleとPi unknown期限切れ。 |
| AC4 | PASS。初期名の予約/競合等の既存限定試験、正式の追加2種でbound UUIDを確認。Pi期限切れでも確定名と書込を保持。 |
| AC5 | PASS。追加2種のlist/read/rename、Qwen waitを@NAMEで確認。既存の開始時UUID固定・失効/交代の実装と試験を保持。 |
| AC6 | PASS。served VueでQwen Code/名前/unknown、実TTYでqwen/zedを確認。Web/TUIの名前TTLと更新、Web decoder23種/report3種の分離。 |
| AC7 | PASS。実TTYで対象tabの候補再取得、Qwen選択/確認/新規spawn/監督線と新paneの観測。shellを含む候補の厳密型・既存起動/継続のT1限定試験。 |
| AC-I1 | PASS。通常Web担当情報のEnter/Escapeと通常TUIのグラフ/追加フォーム、取消後のグラフ復帰。 |
| AC-I2 | PASS。候補変更/取消/最終確認まではpane数不変、最終Enter後の既知の作成/spawn/監督結果。既存の不明/継続の限定試験を保持。 |
| AC-I3 | PASS。実TTYのTab/Space/Enter/Esc、served DOMのTab/Space/Enter/Escapeと実clipboard/wheel。 |
| AC-I4 | PASS。Webの見出し→更新→起点へのfocus、TUIフォーム→グラフ。既存のgeneration/対象固定を保持。 |
| AC-I5 | PASS。実TTYの背景actor受領が不変、ブラウザの送信frame長が不変。通常画面への復帰を確認。 |

既受入の起動・命名・グラフの契約は、それぞれT1の限定試験と従来の受入証拠を利用し、無変更の全シナリオを再実行する条件にはしていない。

## 起動確認（smoke）最終生出力

```text
smoke: 20261204-native-interactive-agent-providers
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --interactive-agent-providers
ok 23 private copied direct images: observed kind and unknown state
ok named Qwen idle and Pi unknown timeout: writes, alias operations, no resend
ok actual TUI graph named agent and finite expiry
ok actual graph pane identity
ok actual TUI cancel, target refresh, Qwen review, spawn, supervisor and observation
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 956ms)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 1 test using 1 worker

[1/1] tests/agent-names-ui.spec.ts:22:1 › real named observation and graph expire and recover on manual refresh
  1 passed (6.7s)
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 未検証の穴・対象範囲

scope内の自動試験skipは0。23種の実配布CLIへのログイン、実モデル・実アカウント、各版の全画面/全runtime形態、他OS・SSH・desktop、正式PSS/CPU比較は今回の対象外。直接像/有限wrapper/title/固定manifestの私有fixtureとしての受入であり、これらの実用環境を全面検証したとは扱わない。Core2・会話報告3・通常task5の対応と操作許可は拡張していない。Vueの新規pane/任意監督のフォームはD3の次の利用操作として継続する。

## 最終R1の表示回帰・修正前

`interactive-providers-report-kind-red-v1`: exit101、39.292秒。報告Claude/観測Qwen・zedを同じframeで表示する既存node試験を拡張し、修正前の描画では報告が消えるため失敗。実コマンドは同名log/receiptを参照。

```text
running 1 test
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... FAILED

failures:

---- view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps stdout ----

thread 'view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps' (3983339) panicked at crates/tui/src/view/tab/graph.rs:1036:9:
assertion failed: frame.contains(&format!("{short} Claude c:0"))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 425 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## 最終R1の表示回帰・修正後

会話報告・ID・子件数の行を従来どおり保ち、観測担当の識別子と名前を次の既存行の先頭へ表示するよう修正。nodeの寸法・pane label・名前なしの文脈表示・操作は維持。`interactive-providers-report-kind-green-v1` はexit0、35.526秒、関係する描画3件PASS。報告Claudeと観測Qwen/zedの同時表示、子件数、実セル上の線とnodeの関係を確認。fmt/diff checkもPASS。CLI/Webを変更していないため、既成功のunitや全体の正式5 groupは再実行せず、更新Sodaの実TTY名前表示・失効だけをコミット済み外部WTで再確認する。

## 最終R1修正後の対象確認

committed外部WT `9bb960d2`、candidate-v3。Sodaのみreleaseビルドし `interactive-providers-shipping-v3` exit0、124.276秒。CLIがTUIへ依存しないことをrootが `cargo tree --locked -p sodactl -e normal --prefix none` で確認し、無変更のCLI/Webはcandidate-v2のSHAと一致する組を再利用した。

`interactive-providers-formal-v4`: exit0、6.057秒。aidev smokeで既存の実TTY名前fixtureをqwenへ適用し、同じnodeのID行と直後の観測名前行、期限切れを確認。実際の修正対象だけを再検証し、既成功のCLI/graph/browserの全結合を再実行していない。生出力:

```text
smoke: 20261204-native-interactive-agent-providers
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && PYTHONDONTWRITEBYTECODE=1 python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/interactive-providers-primary/tui-names-only.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/interactive-providers-primary/candidate-v3/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/interactive-providers-primary/candidate-v3/sodactl
ok actual TUI graph named agent and finite expiry
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

最終検証セットは重複なしRust147件、Web unit14件、正式5 groupの計166。前述の163件に対し関係する描画3件を追加し、正式TTYの再実行を別件には数えていない。最終failed0、scope内skip0。AC6の従来の会話報告は物理観測の名前と別行に保ち、異なる種類を同時表示する回帰の赤→緑と実TTYで受入条件を満たす。その他のACは正式v3の証拠と無変更の経路を継承する。
