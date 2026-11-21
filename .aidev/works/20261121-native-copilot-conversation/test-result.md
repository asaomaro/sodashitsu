# 検証 · GitHub Copilot CLIの現在の会話

## T1の報告と型の確認

独立点検の修正反映後に、プロトコル、記録クレートと配布CLIのテスト257件、実ペインの報告に関わるサーバーテスト92件が通過した。サーバーのignored 5件は別の隔離サーバー起動用。Copilotの2つのIDキー、同値と競合、UUIDの表記、同じ実行での会話切替、旧runの資格の拒否と新runの報告を確認した。

```text
test agent_hook::linux::tests::copilot_start_uses_either_official_uuid_field_and_discards_other_fields ... ok
test agent_report::tests::copilot_start_changes_the_report_without_granting_input_waiting ... ok
test agent_conversation::tests::copilot_conversation_uses_the_exact_uuid_reported_in_the_pane ... ok
test runtime::panes::hub::topology::tests::reports::copilot_start_belongs_to_the_reporting_run_and_replaces_its_current_session ... ok
test result: ok. 92 passed; 0 failed; 5 ignored; 0 measured; 907 filtered out; finished in 16.91s
```

## T2の旧カーソルに対する回帰の再現

正常な記録からcursorを採り、同名の別inodeに会話IDの異なる開始行を置いた。未修正の有界読取りではカーソル無し・ありの両方が記録無しになった。カーソル付きで変更を期待する試験が失敗した。

```text
test source::conversation::copilot_tests::copilot_will_not_follow_links_or_read_replacements_with_a_stale_snapshot ... FAILED
assertion `left == right` failed
  left: None
 right: Some(ConditionChanged)
```

修正後のプロトコルと記録テスト151件が通過した。100件と1件のページ、改行位置、各時刻と役割、両方の子イベント、途中行、時刻と本文の上限、リンクを確認した。置換記録のoffset境界を同じにした試験でも、以前の処理順では失敗、修正後は同じ要求に `ConditionChanged` を返した。

```text
test result: ok. 62 passed; 0 failed; 0 ignored
test result: ok. 75 passed; 0 failed; 0 ignored
test result: ok. 5 passed; 0 failed; 0 ignored
test result: ok. 9 passed; 0 failed; 0 ignored
test source::conversation::copilot_tests::copilot_will_not_follow_links_or_read_replacements_with_a_stale_snapshot ... ok
```
