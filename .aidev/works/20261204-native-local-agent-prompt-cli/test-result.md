# 検証記録

## 初回限定検証
新protocol1/sharedclient21/CLI新unit1/actualCLI5/既存keys2/既存monitor4のunique34件PASS。serverの関連試験は実行に入る前のreleaseコンパイルが180秒のコマンド予算を超え、runnerが終了した。serverケースをFAILとして計上せず未実行とする。全体249.095秒。[ログ](evidence/tests-v1.log) [結果](evidence/tests-v1.json)。実サービス・資格を使わずprivate HOME/tmpで実UIDを保持。

独立点検のcfg/引数修正後は、protocol無featurecheck・新CLIunit/fixtureと未実行server関連だけを行う。shared client21/既存CLI6は不変更なので再実行しない。serverコンパイルに必要な上限は引き上げるが、試験自身のdeadlineと隔離条件は維持する。

## 未検証の穴
新Local/関連入力試験と修正後限定検証、正式committed別worktreeはPASS。fresh final R1指摘0。strict exit0、固定基準の進捗整合/前回比較PASS。履歴保持のmain統合を続くGit操作で実施する。

## T1限定検証の完了
修正後はprotocolの既定featureなしcheck、protocol新1/CLI新unit1/actualCLI5、未実行だったserver agent_keys_tests4（新本文の拒否/実18byte全書込を含む）/scheduled1/notification1がPASS。共有client21/既存CLI6は再実行しなかった。unique Rustは40件。T1 R2独立指摘0、fmt check exit0。新しい配布用sodaのrelease buildもPASS。

修正後runは497.774秒で、server test binaryの最適化ビルド4分22秒、配布serverビルド2分34秒を含む。実行したサーバー試験は関連6件だけで、1528件以上を除外。実サービス/state/アカウントは使っていない。正式実結合はコミット後に一回行う。

T2のPython AST・shell構文PASS、固定CLI helpのprompt入口PASS、cross R1指摘0。配布pair識別をevidence/candidate.jsonへ一度記録。正式結合はT2commitの別worktreeから実行する。

## 正式結合

コミットd1f80ea7を外部worktreeへ展開し、固定pairを使って実UIDを維持した私有HOME/tmp/state/loopbackポートで正式`./scripts/aidev smoke`を一回実行、13.732秒PASS。fixture所有のcodex名のPythonコピーを実PTYで動かし、本物のモデル/アカウント/既存サービスを使っていない。3件の本文とEnterを実captureで照合し、ACK後idleだけでは待機完了にせず、workingを観測した後のidle到達と、別runへの交代後のwritten保持を確認。root/WTの同じcommitted HEAD・製品差分なし・配布SHA・config bytes/mode復元を確認し、既存web/node_modules symlinkは保持した。[ログ](evidence/formal.log) [結果](evidence/formal.json) [呼出し](evidence/formal.py)

```text
smoke: 20261204-native-local-agent-prompt-cli
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-prompt-cli
ok agent prompt: real PTY receipt, activity wait and changed run
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 受け入れ基準との対応

- AC1: PASS — 通常認証/全pane selector/self guardを既存実装から再利用。新serverケースで不正本文/別instance拒否とbracketed本文18byte全書込を実capture照合。正式CLIで3本文とCRを重複なしに確認。現在の空composerのClaude/Codex条件は既存ownerを再利用し、正式fixtureはCodexの形を検証した。
- AC2: PASS — Localのrun/instance/権限/manual世代/gateと既存protected入力処理を独立taskcheck。共有agent keysの3既存ケース、scheduled/notificationの現在画面/前面/変更の関連ケースを通過。新Local専用の全guard変異試験は追加していない。実CLI fixtureでpartial/unknownの無再送/待機なしを確認。
- AC3: PASS — actualCLI fixtureでACK直後idle・活動後到達・unknown/期限・認証失効/別instanceとwritten保持、正式で実working→idleとrun交代の不成功を確認。
- AC4: PASS — no-feature protocol check、1byte/13byte framingとUUID/Outcomeの型相関、有限予算、引数と本文--until、通常認証、書込後exit3/1とstdoutを確認。unique40 Rust、fmt0。通信喪失は既存management境界でunknownにする。
- AC5: PASS — 上記committed別worktreeで通常送信と任意待機、実traceと書込済み結果を確認。関連入力ケースを限定して通過し、手順と限界をdocsへ追記した。

Linuxローカル通常CLIに限定する。個別ジョブとの因果・活動を取り逃した実モデルの完了、全画面バリエーション、他OS/SSH/性能は保証・受入を増やしていない。ノード互換/引継ぎコードは追加していない。

## T3: 手入力との逆ロック順の修正（検証中）

前段の受入記録は当時の結果として保持する。追加一次照合で、`pty/linux/io.rs::write_ready`がInputGateを保持してLocalのauthorizeを呼び、手入力はmanual gateを保持してInputGateを取るため、新Local内のmanual mutex取得が逆順になることを確認。Localだけatomic世代照合へ修正した。既存InputGateが手入力と実書込の順を決めるため、世代拒否を消す修正ではない。

実authority/grant/binding/proofを使い、manual gate保有中のcallbackが待たずに完了することと世代変更後の拒否を検査する回帰を追加。timeoutでもguard解放・thread join・fixture.finish後にassertし、negativeで実サービスやテストが固まったまま残らない。positive限定6件と固定配布buildが現在進行中。修正のみを戻したnegative/厳密なsource復元/同じpositivebinary、修正後の正式起動/fresh final/strict/main統合は未完了。

T3初回positiveはcompile成功後、回帰fixtureのnotice_actor取得Noneで停止（329.527秒、主に最適化build）。普通のHTTP観測は入力imageを保持する経路ではないため、テスト設定を実際の送信と同じbind_held/admit/owner観測へ変更した。製品の修正は変えていない。この失敗は意図した負対照として扱わない。

T3の2回目positiveは回帰設定のowner側Busy応答をunwrapして停止（276.115秒、compile後0.36秒）。実送信の既存loopと同様に、admitとowner観測の両方のBusyをRUN_INTERVALで再試行する形へ揃えた。製品のAtomic修正は不変。独立taskcheckはR2まで実施済みなので、追加のfixture修正はroot一次照合と最終修正レビューに含める。意図したnegativeはまだ実行していない。

### T3 positive-v3（修正候補・進行中）

owner fixtureはadmit/observe両方のBusyに既存RUN_INTERVALで対処。production Local差分はatomic世代照合のまま。回帰1、既存agent_keys_tests4、既存manual enqueue owner1の計6ケースPASS。新回帰は実Local authorityをmanual mutex保持中に呼び、有界待機後に必ず解放・join・fixture回収してから判定し、世代変更拒否も確認。配布build/negative/正式smokeはこの時点で未完了。raw: `.git/aidev-notification-fixtures/local-work-inspection-primary/prompt-lock-positive-v3.log`。

T3 positive-v3 completed exit0, 450.999s: regression1+keys4+manual owner1 allPASS; shipping Soda buildPASS; fmt/diffcheck exit0。positive testbinaryと修正Sodaを保存し、CLIは元の不変更binaryを再利用。識別は `evidence/lock-positive-manifest.json` と `lock-candidate-manifest.json`。negativeはLocalのmutex取得だけを戻す差分で実行中、まだ回帰FAIL証拠には数えない。

### T3 修正前失敗・exact復元・同positive成功

実行: `python3 .git/aidev-notification-fixtures/prompt-lock-primary/negative-v1.py`（root logger `prompt-lock-negative-v1`）。Local branchのmanual mutex取得だけをf13aac3bへ戻した。内側cargo exit101、狙ったmutex待ちの失敗を確認。wrapper exit0、291.180s。setup失敗v1/v2とは区別する。

```text
$ cargo test --release --locked -p sodashitsu-server --lib local_prompt_callback_does_not_wait_for_manual_input_mutex
running 1 test
test runtime::panes::owner::tests::local_prompt_callback_does_not_wait_for_manual_input_mutex ... FAILED

failures:

---- runtime::panes::owner::tests::local_prompt_callback_does_not_wait_for_manual_input_mutex stdout ----

thread 'runtime::panes::owner::tests::local_prompt_callback_does_not_wait_for_manual_input_mutex' (3485152) panicked at crates/server/src/runtime/panes/owner.rs:2547:9:
assertion `left == right` failed: callback waited for the manual-input mutex
  left: None
 right: Some(Some(42))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::owner::tests::local_prompt_callback_does_not_wait_for_manual_input_mutex

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1532 filtered out; finished in 1.96s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

finallyでowner bytes/modeをmanifestと一致させ、SHAを再確認した同一保存positive executableで同回帰1PASS（0.53s）。再compileや別binaryへの差し替えはしていない。`evidence/lock-negative-v1.{json,log}` と `lock-restored-positive.log`。既存40uniqueに新回帰1と既存manual owner1を追加し、work全体42unique Rust PASS。今回限定6のkeys4は元40との重複で加算しない。正式smokeはcommit後に実行予定。

### T3 formal-v1失敗（未受入）

committed HEAD9e3c3a3a、保存fixedpair、実UID/privateHOME/tmp、外部worktreeで実行。wrapper exit4/11.337s。configはexact復元、product不変更。実行raw:

```text
smoke: 20261204-native-local-agent-prompt-cli
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-prompt-cli
Traceback (most recent call last):
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_cli_agent_prompt.py", line 157, in <module>
    exercise(Path(temporary), cli)
  File "/workspaces/sodashitsu-local-work-smoke-dec04/scripts/smoke_cli_agent_prompt.py", line 122, in exercise
    assert waiting.poll() is None
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError
smoke: fail (exit 1)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

working確認時にfixtureが別HTTP agent observeを反復しており、CLIの同run観測間隔への干渉を調べる。子の終了診断をassertに付け、fixtureはPTY状態snapshotからworking画面を確認する形に変更して再実行する予定。最初の失敗時点では子のout/errが失われているため原因確定とはしない。

### T3 修正候補の正式smoke完了

HEAD943d19cb、配布pairはlock-candidate-manifestのfixedSoda+不変更CLI。私有実UID環境、外部committed worktreeで一回（fixture修正後）、exit0/12.593s。前回v1失敗は履歴を残し、同一候補の無目的な再実行はしない。config exact復元、root/worktree同HEAD・product不変更、既存node_modules symlink保持。

```text
smoke: 20261204-native-local-agent-prompt-cli
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-prompt-cli
ok agent prompt: real PTY receipt, activity wait and changed run
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

AC2/AC4はLocal write/manual gate回帰と世代拒否・既存keys/owner共有入力の限定6、AC5は固定候補実server/PTY/CLIの正式smokeで再確認。AC1/3の不変更protocol/client/CLI契約は元40uniqueを再利用。work全体unique42 Rust+正式1=43PASS、failed0/skipped0（失敗/negativeの履歴は上記）。今回の修正受入に未検証の穴なし。その他OS/実provider/未実装起動等へ受入を広げない。rawログ末尾の空行は原出力のため保持。
