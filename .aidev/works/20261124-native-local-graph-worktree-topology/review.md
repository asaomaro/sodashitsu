# Git worktree構成の点検

## タスク点検ログ

### T2の第1回点検

- [must] Gitの終了128は管理外と構文不正でも同じ。実Gitの結果を区別し、設定不正で既存の確認値を消さない。 [conv:-]
- [should] bare本体と通常本体の.git内を、作業ツリーの所属に採用しない。Gitの作業ツリー内判定を用いる。 [conv:-]
- [should] Linuxでパス末尾のCRはパスの一部。診断の整形で実際のキーを変えない。 [conv:-]

### 修正前の実Git試験

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 27s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/04eaa75429d75b4f/out/sodashitsu_server-04eaa75429d75b4f)

running 5 tests
test runtime::git_history::tests::graph_worktree_identity_keeps_malformed_output_and_unlaunched_git_unknown ... ok
test runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership ... FAILED
test runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name ... FAILED
test runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories ... FAILED
test runtime::git_history::tests::graph_worktree_identity_matches_real_git_across_roots_and_separate_metadata ... ok

failures:

---- runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership stdout ----

thread 'runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership' (1112105) panicked at crates/server/src/runtime/git_history/tests.rs:509:5:
assertion `left == right` failed
  left: (Ok(None), Ok(None))
 right: (Err(Failed), Ok(None))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name stdout ----

thread 'runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name' (1112109) panicked at crates/server/src/runtime/git_history/tests.rs:572:5:
assertion `left == right` failed
  left: "/tmp/soda-git-history-22345b29-7065-4169-a05d-bd9193f3fce9/metadata"
 right: "/tmp/soda-git-history-22345b29-7065-4169-a05d-bd9193f3fce9/metadata\r"

---- runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories stdout ----

thread 'runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories' (1112106) panicked at crates/server/src/runtime/git_history/tests.rs:542:5:
assertion `left == right` failed
  left: [Some(WorktreeIdentity { common: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/bare", worktree: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/bare" }), Some(WorktreeIdentity { common: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/checkout/.git", worktree: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/checkout/.git" })]
 right: [None, None]


failures:
    runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership
    runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories
    runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name

test result: FAILED. 2 passed; 3 failed; 0 ignored; 0 measured; 1308 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後のGit関連36件を確認した。第2回点検の残指摘は0件。

### T3の第1回点検

- [must] 現行OSC 7を終了端末用の値から読んでいた。所有端末の現在メタデータを取得する。 [conv:-]
- [must] Gitの有効期間中は前面プロセスの場所も確認していなかった。同じrunのcd直後でも現在の場所を照合してから既存Git判定を使う。 [conv:-]
- [should] 一件のGitが期限切れになると早く確定した別workspaceの判定も失っていた。個別の結果を保持し、全体期限内に確定した判定だけを採用する。 [conv:-]

### T3の第2回点検

- [must] 現在の作業ディレクトリーの変化を確認した直後、Gitの照会が時間切れになると、確認した場所も失って旧所属を使った。確定した場所はGitより先に届け、その場所の判定だけを不明とする。 [conv:-]
- [should] 低速Git試験のシェル文字列に不要な行頭の記号があり、個別の時間切れを作れていなかった。試験は実際に時間切れと速い応答を観測する。 [conv:-]

現行OSCの7件とGit worktree配置の4件が通過した。期限切れでも確認済みの作業場所を採用位置の判断から失わない。条件は独立最終レビューで再確認する。

## 横断点検1

- [must] Gitの結果が早いworkspaceの場所を確認してから遅い別workspaceを待つ間と、位置の計算を待つ間に、同じrunの前面cwdが変わると旧所属が確定や保存に使われ得た。Gitの各結果が揃ったあとと、配置の保存前に現行の場所を確認する。 [conv:-]

## 横断点検2

- [must] 管理外からworktreeに入る場合も配置計算中の場所変化になる。既知のGit管理外を再確認の対象に含め、前の構成と同じに見えても実cwdが変わった回の保存を拒否する。 [conv:-]

## 配置計算後の場所を確認する対照

```text
test runtime::ws::graph::tests::worktree_topology_tests::local_worktree_topology_rechecks_cwd_after_arrangement_computation_before_save ... FAILED
  left: Null
 right: "unavailable"
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1317 filtered out; finished in 0.18s
```

## 独立最終レビュー 1

固定候補 `adecd8d8` は171件通過。AC1–4の被覆と負の対照を照合した。残指摘はmust 1、should 2、nit 0。
- [must] AC2, AC3。保存直前にcwdを読めなかった端末が再確認結果から落ち、古い構成を成功扱いして保存する。実在する末尾 ` (deleted)` を含むパス、実際に削除されたcwd、期限不足で起こり得る。
- [should] AC2, AC3。Git照会中にcwdの移動を割り出した場合、新しい場所のGit照会前でも未所属として5秒間再使用する。
- [should] AC1。Gitのメタデータパスに平文の改行がある場合、同時取得した行を正しく区切れない。
- [must] T7初回点検。前面プロセスのcwdを取得できない場合に、元から現行runのOSC 7を使った配置も保存できなかった。確認の出所を保持し、より弱い証拠で以前の強い確認を置き換えず、同じ出所の現行値は有効とする。
- [must] T7再点検。新しい要求でも以前の前面プロセスの証拠を固定すると、同じ現在OSC 7のパスを使える間に配置がずっと再開しない。新規準備の時点に限って同じパスの現行OSC 7を採用し直す。その後の保存境界では準備に使った証拠を弱めない。タスクの点検2回の後は固定版全体の独立最終レビューで確認する。

## 独立最終レビュー 2

固定候補 `b3097425` は174件通過。残指摘はmust 1、should 0、nit 0。
- [must] AC1, AC3。前面の場所が取得できないとき、新しい配置要求でも前回の前面情報を必須にし、設定上の有効な作業ディレクトリを使用できない。配布版と実PTYを使い、新規の配置要求3回の失敗と前面を戻した後の成功を確認した。
- T8独立点検は指摘0件。実PTYの前面cwdが消失したとき、進行中の変更を保存せず、続く要求が同じ稼働端末の設定に戻って配置できた。ローカルworktree試験8件が通過した。

## 独立最終レビュー 3

固定候補 `b17d4d83`。残指摘はmust 0、should 0、nit 0。新しい要求では現在使える場所を選び、進行中の保存では準備に使った出所を下げない。実際にcwdが消失したPTYで、古い候補の保存なしと次の要求の成功を確認した。直近の固定配布版は関連22件が通過し、前段174件と修正前の証跡も照合した。
