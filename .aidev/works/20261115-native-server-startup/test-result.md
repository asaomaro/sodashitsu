# 検証: native server startup

## T1
- server all-features35件成功（lib6/auth lifecycle17/auth values6/runtime6）。実HTTPWSの認証/読取り/logout・失効/limits/現行UUID/restart/独占lease/不正非上書きを確認。
- current domain10件成功。全workspace/all-features/all-targets compile成功、server/domain all-target clippy/fmt成功。
- AuthService.wait_stoppedは取消待機/worker storage Dropとcold abortのsticky失敗を検証。private IO取消ではworker settlement前のlease保持を確認。R1指摘後、実HTTP待機切断+shutdown+gated accepted auth saveの結合を追加し、保存前session0/停止未完了/重複所有拒否→gate解除後session1/完全停止/即restartを確認。
- 新依存49package追加、既存(name,version) pairの削除ゼロ。WS0.29はAxum current依存へ揃え、無用な0.30二重化なし。TLS/HTTP2等のdefault featureを切り、root primary/source/hash/probeはresearch参照。
- 初回testのUUID fixture API不足をdomain new_idへ修正。初回runtime失敗はpool上限の誤仮定（4→current上限2）で修正。clippy初回collapsible-ifも修正。各rawを別に保持。
- taskcheck T1 R1should1（結合試験不足）、R2ゼロ。指摘は修正前にCLI記録。
- まだserver binary/通常clientを足していない。T2/T3でCLI/実process/production smoke、T4で外部/fresh final。TLS/PTY/Vue/他OS/正式性能は親後続。

## pool上限のstartup回帰: fix-only負対照
修正1行だけcurrent2→誤4へ戻して再build、実HTTPWS startup試験101。負対照中に他build/test/編集を並行しない。finally exact bytes/hash復元、再build同じ試験0。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.20s
     Running tests/runtime.rs (target/debug/build/sodashitsu-server/94e8490714659d58/out/runtime-94e8490714659d58)

running 1 test
test real_http_ws_logout_and_private_native_state ... FAILED

failures:

---- real_http_ws_logout_and_private_native_state stdout ----

thread 'real_http_ws_logout_and_private_native_state' (996427) panicked at crates/server/tests/runtime.rs:54:76:
called `Result::unwrap()` on an `Err` value: Internal
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    real_http_ws_logout_and_private_native_state

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --test runtime`
```

```text
exact bytes restored
SHA256 b53dc38b5803e62902a683234798b96a285b913044692231cbd095a5e6852392
```

HTTP結合gateの追加/formatはこの復元後の別変更で、復元証跡のhashは当時のsourceを示す。

## T2 binary / current CLI
- soda serve/token reset、sodactl login/session/state/logoutを実装。current helpに直接更新、既存debugを維持。CLI全11件/binary引数境界1件/manager error新規unit成功。allconsumer compile/clippy/fmt成功。
- debug binをsourceから再buildし、別processのserve/ready/CLI全操作/no-proxy/normal restart/offline rotation/duplicate owner/admin拒否/SIGTERM/crash再起動/不正非上書き/LAN拒否が成功（t2-final-process-smoke.txt）。/tmp/soda-native-cli-smoke.pyはT3でproduction scriptへ一般化する。実state/稼働serverは不変更。
- T2 R1should1はcanonical base64url検査不足。32bytes decode/再encode一致へ修正しenv不正は通信前exit2、Set-Cookie不正はexit1。R2ゼロ。root発見のmanager JoinError後再wait panicも修正。

## T2 canonical secret fix-only負対照
厳密検査だけを旧alphabet検査へ戻し、再build CLI回帰101（実mock endpoint接触/exit3、期待2）。exact復元、再build正対照0。

```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
warning: unused imports: `Engine` and `engine::general_purpose::URL_SAFE_NO_PAD`
 --> crates/sodactl/src/client.rs:2:14
  |
2 | use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
  |              ^^^^^^  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodactl` (bin "sodactl") generated 1 warning (run `cargo fix --bin "sodactl" -p sodactl` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.59s
     Running tests/server_client.rs (target/debug/build/sodactl/64b8f8fe2f29f996/out/server_client-64b8f8fe2f29f996)

running 1 test
test noncanonical_environment_and_set_cookie_secrets_are_rejected ... FAILED

failures:

---- noncanonical_environment_and_set_cookie_secrets_are_rejected stdout ----

thread 'noncanonical_environment_and_set_cookie_secrets_are_rejected' (1040791) panicked at crates/sodactl/tests/server_client.rs:71:5:
assertion `left == right` failed
  left: Some(3)
 right: Some(2)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    noncanonical_environment_and_set_cookie_secrets_are_rejected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --test server_client`
```

```text
exact bytes restored
SHA256 0610ffd5da97dbae408124a1e411ccaa53f1fd56d6c9e3611c09dd772f5ad6fd
```

## T2 manager wait fix-only負対照
Errでもcompleted handleをtakeする修正だけを戻し、再build unit101（JoinHandle polled after completion）。exact復元、再build正対照0。両負対照は他build/test/編集/reviewer作業を並行しない。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.23s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/cc4b93585545d9a0/out/sodashitsu_server-cc4b93585545d9a0)

running 1 test
test runtime::tests::failed_manager_join_is_consumed_before_another_wait ... FAILED

failures:

---- runtime::tests::failed_manager_join_is_consumed_before_another_wait stdout ----

thread 'runtime::tests::failed_manager_join_is_consumed_before_another_wait' (1041295) panicked at /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tokio-1.54.1/src/runtime/task/core.rs:427:22:
JoinHandle polled after completion
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tests::failed_manager_join_is_consumed_before_another_wait

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
exact bytes restored
SHA256 7dc41d3411cd0776aaac698d43c9526883e5df561f51d1b4d90c36bdfaa47bc9
```

## T3 production入口と資料
release soda/sodactlをbuildし、scripts/smoke_server.pyで実CLI+HTTP+WS/失効とnormal restart/offline rotation/duplicate owner/SIGTERM/crash restart/不正非上書き/LAN拒否/no-proxyを確認、exit0。artifact hash/sourceHead60f6ff7はt3-production-artifacts.json。旧source/state/credentialは使用しない。current configを15入口へ直接更新、server-runtime.md/認証/README/親進捗を同期。Python構文/shell構文/diff check成功。

正式製品性能・他OS・TLS/LAN・PTY/Vue未完了。外部committed smoke/fresh finalはT4。

## T3 no-proxy試験の強化
cross R1should1を修正前にreport。NO_PROXY/no_proxyを空にし、HTTP/HTTPS/ALL proxyの大小文字をすべて試験所有の未listen portへ固定。release positive成功。CLIの.no_proxy()だけを一時削除し再build→smoke1（login NetworkError、期待0）を確認。exact bytes復元/再build→smoke0。負対照中は他build/test/編集/reviewer作業を並行しない。product sourceは60f6ff7へexact復元済み。

```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.67s
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_server.py", line 75, in <module>
    session=cli('login',url,token=token);assert len(session)==43
            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_server.py", line 27, in cli
    assert p.returncode==expected,(action,p.returncode,p.stderr)
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: ('login', 1, '{"error":{"message":"server request failed or response was invalid","name":"NetworkError"}}\n')
```

```text
exact bytes restored
SHA256 0610ffd5da97dbae408124a1e411ccaa53f1fd56d6c9e3611c09dd772f5ad6fd
```
