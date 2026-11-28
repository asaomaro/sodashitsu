# テスト結果: 選択SSH先のGit閲覧

## T1: Bの認可・PJ・Git子の所有

- source/tests固定後のrelease server test binaryを保存。同じbinaryでbridgeの新規3件、git_history44件、HTTP Git6件成功。名前の集合で重複を除くと51件（フィルターの53件を単純加算しない）。各実行0 failed/0 ignored。全server1435件を実行したとは主張しない。
- 実Gitの四種類の結果、通常HTTP routerの四成功と別role拒否、bridge資格単体・別actor/role・別runtimeの拒否、detach中の子回収と二枠・同realm resumeのfresh read、PJ epoch変更を確認した。通常localやoperatorの関連Git試験も同じbinaryで成功。
- binary `.git/aidev-notification-fixtures/remote-git-t1/server-tests` SHA256 `795ea5ddb65cb99e376a6073037ad343616262ec73989119eeecf7b0e450804a`（root再計算一致）。rawは同dirの `bridge-final.log` / `git-history-final.log` / `http-final.log` / `final-rebuild.log` / `fmt.log`。`cargo fmt -- --check` と製品sourceの `git diff --check` 成功。既存release targetだけを使用。
- 初期のcompileは型確認用。実子・repo・HTTPの試験をまとめた後のbuildでHTTP試験1件が失敗した。共通json_postのHostはbridge用machine.invalidで、通常routerの許可authorityと一致していなかった。試験helperだけを実fixtureのauthorityへ合わせ、製品のorigin/Host検査は維持した。修正後の新binaryで成功した。試験コードの是正であり、製品の回帰を修正した負対照とは扱わない。

### 失敗の証跡

```text

running 3 tests

thread 'runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor' (2002153) panicked at crates/server/src/runtime/bridge/service_tests/git_owner.rs:129:9:
assertion failed: git_http(&shared, actor.clone(), path,
            &body.to_string()).await.starts_with("HTTP/1.1 200")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor ... FAILED
test runtime::bridge::service_tests::git_owner::bridge_git_discards_result_after_project_epoch_changes ... ok
test runtime::bridge::service_tests::git_owner::bridge_git_child_is_reaped_on_detach_and_resume_has_fresh_ownership ... ok

failures:

failures:
    runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 1432 filtered out; finished in 0.28s

```

### 修正後

```text

running 3 tests
test runtime::bridge::service_tests::git_owner::bridge_git_discards_result_after_project_epoch_changes ... ok
test runtime::bridge::service_tests::git_owner::bridge_git_child_is_reaped_on_detach_and_resume_has_fresh_ownership ... ok
test runtime::bridge::service_tests::git_owner::git_bridge_owner_requires_current_matching_terminal_actor ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1432 filtered out; finished in 0.52s

```

## 受け入れと起動確認の未完範囲

T1はB内部の通常Git処理と認可の検証。A/Bの新しいGit allowlist・capability、HTTP完全Closeの取消伝搬、Webの接続先と復帰、配布物のE2E・固定コミットsmokeはT2〜T4/test工程で確認する。現時点でwork全体は未受入。B各要求内PJ epochとWebが観測する更新の保証範囲はdesign/D2に従い、要求間の不可視ABAやinode連続性は証明しない。
