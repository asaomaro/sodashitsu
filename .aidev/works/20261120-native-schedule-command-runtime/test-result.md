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
