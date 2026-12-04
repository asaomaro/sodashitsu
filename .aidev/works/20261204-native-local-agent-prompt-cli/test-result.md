# 検証記録

## 初回限定検証
新protocol1/sharedclient21/CLI新unit1/actualCLI5/既存keys2/既存monitor4のunique34件PASS。serverの関連試験は実行に入る前のreleaseコンパイルが180秒のコマンド予算を超え、runnerが終了した。serverケースをFAILとして計上せず未実行とする。全体249.095秒。[ログ](evidence/tests-v1.log) [結果](evidence/tests-v1.json)。実サービス・資格を使わずprivate HOME/tmpで実UIDを保持。

独立点検のcfg/引数修正後は、protocol無featurecheck・新CLIunit/fixtureと未実行server関連だけを行う。shared client21/既存CLI6は不変更なので再実行しない。serverコンパイルに必要な上限は引き上げるが、試験自身のdeadlineと隔離条件は維持する。

## 未検証の穴
serverの新Localと既存共有入力の関連試験、修正後限定検証、正式committed別worktreeとfresh final/strict/main統合は未完了。

## T1限定検証の完了
修正後はprotocolの既定featureなしcheck、protocol新1/CLI新unit1/actualCLI5、未実行だったserver agent_keys_tests4（新本文の拒否/実18byte全書込を含む）/scheduled1/notification1がPASS。共有client21/既存CLI6は再実行しなかった。unique Rustは40件。T1 R2独立指摘0、fmt check exit0。新しい配布用sodaのrelease buildもPASS。

修正後runは497.774秒で、server test binaryの最適化ビルド4分22秒、配布serverビルド2分34秒を含む。実行したサーバー試験は関連6件だけで、1528件以上を除外。実サービス/state/アカウントは使っていない。正式実結合はコミット後に一回行う。

T2のPython AST・shell構文PASS、固定CLI helpのprompt入口PASS、cross R1指摘0。配布pair識別をevidence/candidate.jsonへ一度記録。正式結合はT2commitの別worktreeから実行する。
