# テスト結果: 拡張設定・承認・無効状態

## 実行したもの
- cargo fmt --all --check / clippy --workspace --all-features --all-targets --locked --offline -- -D warnings: pass。
- cargo test --workspace --all-features --locked --offline: **142 passed / 0 failed / 0 ignored**（共通persistのcompile-fail2含む）。全生出力workspace-tests.txt。
- workspace no-default-features build / release build --locked --offline: pass。extension-hostのnormal/default dependency treeは自身のみ。
- 原典oracle再採取はbyte一致。oracle-regeneration.jsonにfixture SHA256/固定HEAD/tracked cleanを記録。原典/live/stateは変更していない。
- 29e437dの外部detached worktreeで全10smoke pass。条件external-smoke-env.json、configはbyte一致復元、全生出力external-smoke.txt。

## 受け入れ基準ごとの判定
- AC1: pass — parser157+edge20/path18、UTF16 stringify41、Unicode746rangesを全codepoint比較。未知key順/重複/shape/default/深いunknown、Zod code point長と手書きUTF16長を区別。pure Windows PathFlavorと実OSを混同しない。
- AC2: pass — 原典の実file32/root13/gitConfig10を採取。file32/root12/config10は一致、巨大.gitの1件はD9の64KiB拒否差を明示確認。missing/symlink/.soda/owner/mode/sticky/groupWritable/UTF8/BOM/size/canonical root、root UTF16長/非UTF8拒否/取消伝播/sharedpoolを9testsで検証。growth/shortread/同fd交換は別work共通persistの実file/注入IO試験を継承する。
- AC3: pass — digest15/key8/lookup9、approval10/state9の純粋readと実file read、isolated UTF16/未来版Infinity/重複/前承認/拒否優先を確認。tabView/viewsをfingerprintへ追加しない。
- AC4: pass — 原典approval5/state7 mutationを実storeで比較、retention3のISO一致/LegacyOrderingRequired保持。lease下の別instance最新read/同時更新、clone busy/queued cancel/lock待ち取消、future/unreadable保護とcorrupt再作成、unchanged revoke、signature権限変更、rename error Unknownのdomain wrapper伝播を12testsで検証。末尾のprepare/commit競合/cleanup/effectの実gateと負対照は共通persist test-resultへ参照。storeは同じContext/leaseを必ずPreparedWriteへ渡すことをtaskcheck/crossで確認する。
- AC5: pass — release config smokeでuser/project/root/digest/approve/deny/revoke/disabled/reload/future保持、登録commandを実行しない。taskcheck T1–T5は各0、cross0。正式最終独立reviewは次工程。

## 失敗の証跡
正式test工程は失敗なし。codingの主担当原典照合でZod4.6.5のmax/minがcode pointsと判明し修正。以下はそのfixだけ戻した実負対照とbyte一致復旧後の出力。共通persistのdeadline/CASと後続IO確認の負対照は[共通work](../20261114-secure-file-transactions/test-result.md)に生出力を保存済み。

```text
$ revert only Zod code-point length fix; cargo test --features config --test config every_original_config_case
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.42s
     Running tests/config.rs (target/debug/build/sodashitsu-extension-host/5329b18b382c2d29/out/config-5329b18b382c2d29)

running 1 test
test every_original_config_case ... FAILED

failures:

---- every_original_config_case stdout ----

thread 'every_original_config_case' (1204399) panicked at crates/extension-host/tests/config.rs:49:9:
assertion `left == right` failed: "description-101-emoji"
  left: Object {"entries": Array [], "problem": String("extensions.json: extensions[0].description: 説明は 200 文字までです")}
 right: Object {"entries": Array [Object {"allow": Array [], "command": String("echo synthetic"), "cwd": Null, "description": String("😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀"), "enabled": Bool(true), "id": String("hello"), "onUnresponsive": String("pass")}], "problem": Null}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    every_original_config_case

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test config`
exit=101
fixed source restored byte-for-byte, sha256=9a3d0548ecd0bb29af378236508bb0a01b63086176329d15b73809eb02d04d72
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.43s
     Running tests/config.rs (target/debug/build/sodashitsu-extension-host/5329b18b382c2d29/out/config-5329b18b382c2d29)

running 4 tests
test codepoint_limits_and_no_payload_in_debug ... ok
test bounded_input_deep_unknown_and_last_wins ... ok
test path_flavors_match_original_node_path_variants ... ok
test every_original_config_case ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

```

## 起動確認（smoke）

```text
smoke: 20261114-extension-config-approval
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-config-external-04z55fo7/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
smoke: pass (exit 0, 10 本)
```

## 未検証の穴 / 上位への引継ぎ
- 本実IOはLinux x86_64/WSL2 local FS（stat表示ext2/ext3）。Windows/macOSはUnsupported、pure Windows path18件を実OS成立とは扱わない。実chown競合、network FS/旧Node混在writer/非協調same-UID/rootは共通層と同じく未検証。初回計画停止と同時writer整理へ残す。
- 根拠が64KiBを超える.git/config、非UTF8 canonical OS pathは不採用。256超で比較用stampが非ISOなら書換えを拒否しdata保持。これらの全同値を達成済みとは扱わない。
- 生成JSONの512/128KiB上限とstate新key長guardを追加し、後から読めなくなる出力を防ぐ。正常instance keyはASCII最大137で影響しない。fsync無しatomic replace、開始済syscallの有限停止保証なし。
- atはhost UTC clockから決定時にcaptureして渡す。StateStoreは上位session lockによる単一writerが前提、clone busyをsession所有の代替にしない。実session/serverへの結線は後続。
- このworkは拡張を起動しない。root/現在設定/digest/承認/disabledの起動直前再確認、未確定write中の起動見送り、取消対象runの隔離/停止、scope/routing/forward JSON正規化/pump/restart/package導入は未実装。parent T4/T6と製品全体は未完了。
