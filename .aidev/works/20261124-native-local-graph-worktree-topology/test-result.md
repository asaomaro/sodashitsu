# 試験結果 · Git worktreeのローカルグラフ構成

## 初回の固定版

固定候補 `535969ae` でGit worktree向けの6件は通過した。既存の確定改訂通知の試験が、固定版の全体実行で出力解放用の試験チャネルを失った。

```text
---- runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits stdout ----

thread 'runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits' (1254040) panicked at crates/server/src/runtime/ws/graph/tests/revision_watch_tests.rs:85:22:
called `Result::unwrap()` on an `Err` value: SendError { .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits

test result: FAILED. 55 passed; 1 failed; 0 ignored; 0 measured; 1263 filtered out; finished in 294.66s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101)
```

固定版の同じ実行ファイルで失敗を再現した。出力停止のテスト用処理を別のワーカーで待つよう直し、同じ試験が修正候補で4回連続で通った。

```text
revision-watch-async-repeat.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.57s
revision-watch-async-repeat.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.56s
revision-watch-async-repeat.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.64s
revision-watch-async-fixture.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.57s
revision-watch-exact-retry.log:thread 'runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits' (1257652) panicked at crates/server/src/runtime/ws/graph/tests/revision_watch_tests.rs:85:22:
revision-watch-exact-retry.log:called `Result::unwrap()` on an `Err` value: SendError { .. }
revision-watch-exact-retry.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 4.15s
```

## 固定した修正候補

候補 `adecd8d8d064cdda8f938ca2e77e96c3898f4abf` は47件の所有PTY、7件の実端末、17件の幾何、36件のGit、6件のローカルworktree、56件の通常グラフと、配布バイナリ2経路の計171件が通過した。

- AC1。実Gitの本体、二つのlinked worktree、別名の重複、通常workspace、未コミットを確認した。ローカルの現在場所、所有された前面と設定の場所を優先順で扱う。
- AC2。通常管理と実PTYで遅いGitの間も入力とACKが進んだ。移動後の古い場所の再使用、探索中の場所の変更、計算完了後の保存直前の変更と、その後の再取得を実端末で照合した。
- AC3。代表の順序と交代、確定した座標、個別の囲い、および配置と直接編集の重なり規則を同じ構成で確認した。
- AC4。隔離ツリーで固定版を再ビルドした。負の対照により古い場所の採用、端末処理を止める待ち、保存前の再確認の欠落を検出した。

```text
test result: ok. 47 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.16s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 66 filtered out; finished in 0.00s
test result: ok. 36 passed; 0 failed; 0 ignored; 0 measured; 1283 filtered out; finished in 8.72s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 1313 filtered out; finished in 2.63s
test result: ok. 56 passed; 0 failed; 0 ignored; 0 measured; 1263 filtered out; finished in 289.66s
ok worktree topology: actual Git main, two linked worktrees, duplicate and ordinary workspace
ok worktree topology: ordinary terminal input and ACK during Git discovery (0.040s)
d96d9483e2b8d91880950f5b75ee36dac007e31d05665b75f37d36fe8449d3c3  /workspaces/sodashiitsu-rust/target/release/soda
smoke: pass (exit 0)
```

## 負の対照

```text
negative control for lost and obsolete directory evidence: detected
negative control for blocked ordinary input: detected
control-before-save-location.log:thread 'runtime::ws::graph::tests::worktree_topology_tests::local_worktree_topology_rechecks_cwd_after_arrangement_computation_before_save' (1211511) panicked at crates/server/src/runtime/ws/graph/tests/worktree_topology_tests.rs:175:5:
control-before-save-location.log:  left: Null
control-before-save-location.log: right: "unavailable"
control-before-save-location.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1317 filtered out; finished in 0.18s
control-blocked-pty.log:AssertionError: PTY waited on Git discovery for 0.653s
control-old-directory.log:thread 'runtime::panes::graph_worktrees::tests::local_worktree_topology_checks_a_live_shell_cd_before_reusing_git_identity' (1200478) panicked at crates/server/src/runtime/panes/graph_worktrees.rs:545:9:
control-old-directory.log:thread 'runtime::panes::graph_worktrees::tests::local_worktree_topology_keeps_the_representative_and_rejects_a_retired_origin' (1200541) panicked at crates/server/src/runtime/panes/graph_worktrees.rs:403:9:
control-old-directory.log:  left: []
control-old-directory.log: right: [67004d36-0688-4191-a55e-93d7cb4611c4, 324593c9-c0b0-4858-b1a2-c70100761d3a]
control-old-directory.log:test result: FAILED. 2 passed; 2 failed; 0 ignored; 0 measured; 1313 filtered out; finished in 1.91s
```

## 独立レビューで追加した修正前の出力

固定候補 `adecd8d8` へ試験だけを加えた。末尾の有効な名前、実際に削除したcwd、移動先の再問合せ、一つの改行を含むGitの名前が失敗した。

```text
review-negative-r2.log:thread 'runtime::panes::graph_worktrees::tests::local_worktree_topology_checks_a_live_shell_cd_before_reusing_git_identity' (1309919) panicked at crates/server/src/runtime/panes/graph_worktrees.rs:667:9:
review-negative-r2.log:assertion `left == right` failed
review-negative-r2.log:  left: []
review-negative-r2.log: right: [469e2bfc-01ba-4d9b-853a-10fd7d06c4f8, aea6362d-a0c8-4d25-acbf-fe28ac43fef5]
review-negative-r2.log:thread 'runtime::ws::graph::tests::worktree_topology_tests::local_worktree_topology_rechecks_a_literal_deleted_suffix_before_save' (1310001) panicked at crates/server/src/runtime/ws/graph/tests/worktree_topology_tests.rs:211:5:
review-negative-r2.log:assertion `left == right` failed
review-negative-r2.log:  left: Null
review-negative-r2.log: right: "unavailable"
review-negative-r2.log:thread 'runtime::ws::graph::tests::worktree_topology_tests::local_worktree_topology_refuses_to_save_without_a_current_directory' (1310158) panicked at crates/server/src/runtime/ws/graph/tests/worktree_topology_tests.rs:211:5:
review-negative-r2.log:assertion `left == right` failed
review-negative-r2.log:  left: Null
review-negative-r2.log: right: "unavailable"
review-negative-r2.log:test result: FAILED. 5 passed; 3 failed; 0 ignored; 0 measured; 1314 filtered out; finished in 2.98s
review-negative.log:thread 'runtime::ws::graph::tests::worktree_topology_tests::local_worktree_topology_rechecks_a_literal_deleted_suffix_before_save' (1304382) panicked at crates/server/src/runtime/ws/graph/tests/worktree_topology_tests.rs:197:5:
review-negative.log:assertion `left == right` failed
review-negative.log:  left: Null
review-negative.log: right: "unavailable"
review-negative.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1320 filtered out; finished in 0.17s
review-negative.log:thread 'tokio-rt-worker' (1304439) panicked at crates/server/src/runtime/git_history/tests.rs:577:14:
review-negative.log:called `Result::unwrap()` on an `Err` value: Failed
review-negative.log:thread 'runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_line_feed_in_the_metadata_name' (1304435) panicked at crates/server/src/runtime/git_history/tests.rs:76:18:
review-negative.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1320 filtered out; finished in 0.01s
review-negative.log:thread 'linux::observation::tests::owned_foreground_working_directory_tracks_the_shell_and_its_live_job' (1304584) panicked at crates/pty/src/linux/observation/tests.rs:576:28:
review-negative.log:called `Result::unwrap()` on an `Err` value: Unavailable
review-negative.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 46 filtered out; finished in 0.01s
```

修正候補の対象確認は所有PTY47件、Git37件、実worktree8件が通過した。元からOSC 7を使う場合、実cwdの喪失で準備済み書込みを拒否する場合、次の要求が同じ場所のOSC 7で準備し直す場合を区別した。

## 再確認と改行を含む固定配布版

候補 `b3097425b4dab9e41f4db93335ba881c0b5c38b9` で計174件が通過した。通し試験で、Git照会後と配置計算後の実cwd、現在OSC 7と設定上の場所、実在の末尾名・消失した場所、改行を含むGitのメタデータ、配布バイナリでの入力とACKを照合した。

```text
test result: ok. 47 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.22s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 69 filtered out; finished in 0.00s
test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 1285 filtered out; finished in 8.26s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1314 filtered out; finished in 3.48s
test result: ok. 56 passed; 0 failed; 0 ignored; 0 measured; 1266 filtered out; finished in 283.98s
ok worktree topology: actual Git main, two linked worktrees, duplicate and ordinary workspace
ok worktree topology: ordinary terminal input and ACK during Git discovery (0.042s)
5188cb5fb45e9c373b17ceb3d30d5b5f97fc1394ae120ef05b5ab679b4f6ff73  /workspaces/sodashiitsu-rust/target/release/soda
smoke: pass (exit 0)
```

## 新規要求で設定上のcwdを選ぶ試験の修正前の出力

```text
soda SHA256: 5188cb5fb45e9c373b17ceb3d30d5b5f97fc1394ae120ef05b5ab679b4f6ff73
initial: 1
fresh placement write: {'code': 'unavailable'}
fresh placement write: {'code': 'unavailable'}
fresh placement write: {'code': 'unavailable'}
same placement write after restoring foreground: 2
```

## 新規要求の作業場所選択を含む固定配布版

候補 `b17d4d8387704958ea29fc4d0b06e0ef1de013cd` に対し、変更に関係するローカルのGit、手動配置、通常配置、改訂購読と配布バイナリの計22件が通過した。前段の固定版174件と合わせ、修正した経路を再確認した。

```text
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1315 filtered out; finished in 3.36s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 3.78s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 1319 filtered out; finished in 2.95s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1320 filtered out; finished in 1.55s
ok worktree topology: actual Git main, two linked worktrees, duplicate and ordinary workspace
ok worktree topology: ordinary terminal input and ACK during Git discovery (0.037s)
1b0d18d7ecbae678af0f43dd8550c8d8854ffdbb79562cf701fa983c416f6fad  /workspaces/sodashiitsu-rust/target/release/soda
smoke: pass (exit 0)
```
