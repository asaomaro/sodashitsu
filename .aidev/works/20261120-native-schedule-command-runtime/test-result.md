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
