# 検証結果

## T1 · 実保存と公開

`cargo test --offline --locked -p sodashitsu-server --lib runtime::schedules` の3件が成功した。保存後に公開するrevision、起動時に同じ実行IDを中断として保存すること、不正文書の内容の保持を実ファイルで検証した。状態ルートを差し替えて保存が拒否された場合、以前の文書と公開済みrevisionが維持された。

公開処理だけを保存より前へ移動した負対照。

```text
test runtime::schedules::store::tests::schedule_failed_replacement_keeps_the_last_published_revision ... FAILED
assertion failed: !observed.has_changed().unwrap()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 878 filtered out
```

## T2 · 実行所有とLinuxの子グループ

`cargo test --offline --locked -p sodashitsu-server --lib runtime::schedules` の11件が成功した。4件を同時起動し、同じ予約と五件目の手動要求を拒否し、別の定期予約は1件の確実な終了後に開始した。割当保存失敗は起動を増やさず、受理後の切断は同じ実行を決着させた。作業先の置換は割当時のディレクトリとワーカーが開いた後の両方、ワークスペース削除は開始前と実行中の両方で確認した。期限と通常停止で実際のシェルを回収し、履歴は同じ実行IDの中断となった。既存の project_exec の14件とプロジェクト世代の5件も成功した。

割当のディレクトリとワーカーのディレクトリの同一性比較を外した負対照。

```text
test runtime::schedules::tests::pinned_directory_replacement_prevents_shell_spawn ... FAILED
assertion failed: matches!(commands.start(run.clone(), target).unwrap().wait().await, Err(Failure::ProjectChanged))
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 883 filtered out
```

保持したライフサイクルガードを単なる状態チェックに変えた負対照。

```text
test runtime::schedules::tests::an_owned_spawn_orders_concurrent_stop_after_the_launch ... FAILED
assertion `left == right` failed
  left: Ok(())
 right: Err(Timeout)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 887 filtered out
```

## T3 · 通常CookieのRESTと購読した接続

`cargo test --offline --locked -p sodashitsu-server --lib schedule` の15件が成功した。未着の本文より先に401、ログアウト後の拒否、不正キー、上限+1、存在しないワークスペース、保存済みrevisionの通知、通常の非購読接続、削除後の履歴を実HTTP/WSで検証した。実ブリッジの端末資格では管理RESTが404、購読がポリシー違反で閉じ、revisionは不変だった。

本文を受け取る前の認証だけを外した負対照。

```text
test runtime::http::schedules::tests::schedule_authentication_rejects_unread_body_and_revoked_session ... FAILED
called `Result::unwrap()` on an `Err` value: Elapsed(())
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 890 filtered out
```

## T4と全体点検 · Linux配布と並行停止

`c08498d` の配布ビルドで、実ログイン、購読revision、保存した予約の編集、実シェルの作業先・環境・終了コード、削除後の履歴を通した。サーバー停止で子のグループを回収し、停止前に保存した文書を再起動へ渡すと旧IDは中断のままで、新しい一回予約だけが別IDで起動した。起動時に時刻を過ぎていた間隔は次回へ進んだ。実HTTP 409を使用する試験とテスト環境の停止待ちも追加した。

全体点検で追加した試験は別ワークスペースの予約保存を実ワーカーで停止したまま、既存子の停止と回収を確認する。修正前の負対照は2秒で失敗した。

```text
live schedule group was not reaped during unrelated persistence
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 891 filtered out; finished in 2.06s
```

実行単位で失効を監視した後、対象16件が全件成功した。先行候補 `c08498d` のサーバーライブラリ全体は883件成功、失敗0、別バイナリ等が必要な8件は既定どおり除外した。

## 最終配布ビルド

独立したrelease worktreeの `c0691c8` で `aidev smoke` の `--schedule-runtime` が成功した。Rust予約コア21件とサーバーの対象16件が成功し、Linux配布バイナリで以下を確認した。

```text
native schedules: current auth, revisions, cwd/environment/exit, deletion history, group stop, restored interrupted ID, overdue once and skipped interval passed
smoke: pass (exit 0)
```

同じ候補の固定されたテスト実行ファイルでサーバーライブラリ全体を実行し、884件成功、失敗0、既定除外8件を確認した。

## 最終R1の負対照

Tokioの独立試験で、同じreadyの管理キューとゼロ長sleepを1000回競わせると自動処理0件、管理処理1000件だった。製品の `wait_for` も同じ条件を使う確認では、修正前に次の失敗を得た。

```text
test runtime::schedules::owner::tests::due_automatic_job_wins_over_the_continuously_ready_request_queue ... FAILED
  left: 0
 right: 64
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 892 filtered out
```

独立レビューの隔離配布試験では、サーバーをSIGKILLして再起動すると、前回の実行IDは中断になり、以前の子が残っていた。新しい手動要求は別IDで起動した。独立レビューが両方のテスト用グループを回収した。回収の受け入れ試験は通常のサーバー停止と実行期限、作業先失効で行っている。

期限済み候補を直ちにreadyとした修正後、回帰試験の64回全てで自動処理を先に選び、予約とサーバーの対象17件が全て成功した。

## R2配布ビルド

独立したrelease worktreeの `4fd0814` で `aidev smoke --schedule-runtime` 相当の構成を使用した。予約コア21件、サーバー対象17件、実配布バイナリでの認証・予約の保存・実シェル・通常停止・再起動が全て成功した。

同じR2候補の固定したサーバーテスト実行ファイルで、全885件成功、失敗0、既定除外8件を確認した。
