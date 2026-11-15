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
