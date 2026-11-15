# 検証記録（coding中）: 登録編集Vue

## 実行したもの
- T1: pnpm --dir web build（vue-tsc/Vite）成功、frontend全119件成功（skip0）。t1-build.txt / t1-tests.txt。
- raw body保持の保護1点だけをJSON.parse/stringifyへ戻し、実build→指定試験失敗→source bytes/SHA厳密復元→実build→全119成功。t1-negative-env.json、negative-raw-body.py。負対照の5 skippedは意図的なtest-name選択で、正対照全119はskip0。

## 失敗の証跡
T1初回typecheckでnever関数のconst宣言によるTypeScript narrowingエラー。function宣言にして成功。生出力:

```text
$ pnpm --dir web typecheck
$ vue-tsc --noEmit
src/registrations.ts(46,17): error TS18046: 'doc.extensions' is of type 'unknown'.
src/registrations.ts(47,26): error TS7006: Parameter 'e' implicitly has an 'any' type.
src/registrations.ts(47,98): error TS7006: Parameter 'e' implicitly has an 'any' type.
[ELIFECYCLE] Command failed with exit code 2.
```

保護1点だけの意図的な負対照:

```text
$ pnpm --dir web exec vitest run tests/registrations.test.ts -t 'preserves exact duplicate keys'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/registrations.test.ts (6 tests | 1 failed | 5 skipped) 9ms
   ❯ current registration wire and raw entry ownership (6)
     × preserves exact duplicate keys, numeric overflow and escapes for native server rejection 8ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/registrations.test.ts > current registration wire and raw entry ownership > preserves exact duplicate keys, numeric overflow and escapes for native server rejection
AssertionError: expected '{"operation_id":"11111111-1111-4111-8…' to contain '"entry": { "id":"sample", "enabled":f…'

- Expected
+ Received

- "entry": { "id":"sample", "enabled":false, "enabled":true }
- }}
+ {"operation_id":"11111111-1111-4111-8111-111111111111","target":{"scope":"user"},"version":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","edit":{"kind":"replace","id":"sample","entry":{"id":"sample","enabled":true}}}

 ❯ tests/registrations.test.ts:40:20


⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 5 skipped (6)
   Start at  08:24:17
   Duration  207ms (transform 75%, import 14%, tests 8%, worker 2%)

```

## 起動確認（smoke）
正式test工程でcommitted外部worktreeの全18入口/全browserを検証する。T1のunit/build成功だけで画面の起動やleaf全体を合格にしない。

## 未検証の穴
T2 editor/実browser/入力・focus/結果観測、T3文書・全体回帰・外部smoke/fresh finalは未完了。
