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
