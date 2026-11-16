# 検証記録（runtime consumer実装中）

## T1 同期source
Hubの現在documentをSourceへ集約し、初期bindを実ControllerLinkで一度だけ行う。保存前にbound/期待Arcを検査し、保存後に同期Registry公開→document write→watchを行う。Registryとdocument write lockを同時に保持しない。with_currentは同じArcだけを認め、callback中read lockを保持する。Hostからdocument watchと管理前再publishを削除した。readLog/登録readは現在sourceを変更する入口を持たない。

新source4件を含む82 unique（server lib49/extension_controls7/extension_registrations10/extension_runtime6/panes6/topology4）passed / 0 failed / 0 skipped。test-threads=4で無関係なfixture間の負荷を制限し、各試験内の実並行性は維持。`t1-positive.txt`に実fixture build/全82/clippy server all-target all-feature -D warnings/root fmtのraw。Rust fixtureは`target/debug/soda-extension-fixture`を明示環境変数SODA_TEST_EXTENSION_BINで指定し、実Rust/Node/実認証/保存を使う。display Broker/HTTP/WSそのものはまだ実装しておらず、この結果で完成としない。

### 既存の保存・終了契約との競合を修正
初回の実退行検証で、停止中に受理済みdomain保存が完了すると、既に停止したControllerへのscope公開が失敗して正常終了がPersistenceになる不具合を捕捉した。`t1-initial-shutdown-failure.txt`が全raw。

```text
test runtime::tests::disconnected_workspace_create_and_shutdown_settle_child_domain_save_and_lease ... FAILED
called `Result::unwrap()` on an `Err` value: Persistence
test result: FAILED. 47 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.17s
```

Source.publishが失敗したscope公開を許容するのは実Clients.status()==Stoppingのときだけで、受理済み保存後のdocument完了を反映する。Running/Faultは引き続き拒否。これは通常の終了所有で、旧readerや初回移行用の救済ではない。新単独testで3状態を確認し、既存の実IO保留/取消/終了/lease testもpass。修正だけ外す負対照でも同じ実testのFAILED/exit101を再確認した。

### その他の開発中の検証
初回compileで移動したsnapshot helperのmacro/visibility・新Sourceへ切り替える別moduleのfixture・test用UUID helperの指定を訂正した。旧watchを通知せず書き換え、Reloadで初めて公開させる試験は、撤去した内部経路だけを前提にするため削除。代わりにactual runのAuthorityを保持し、watchを誰も処理していなくても削除paneが即拒否されるsource試験を追加した。

既存registration fixtureでは初期maintenanceと競合したrejected status、およびqueued readの正規Busyを観測（`t1-initial-registration-failure.txt`/`t1-initial-owner-queue-failure.txt`）。単独の登録testは成功した。fixtureはBusy/read-onlyなら現在readを再確認し、登録mutationはterminal rejected+busy+effect noneを確認した場合だけ、別のknown IDで新しい試験操作を明示的に作る。3秒で有限、同ID/不明な結果を再送しない。他のrejectionは失敗させる。製品のmutation retry/認証/実effectを変えていない。

## T1 負対照
current Arc・一度だけのbinding・保存前のunbound拒否・同期Registry公開・Stopping時の受理済み完了の5保護を一箇所ずつ外し、実rebuild/指定FAILED/exit101を確認した。その間は他edit/build/reviewを停止し、各回finallyでexact bytes/SHA256復元した。rawは`t1-negative-*.txt`、指定testとSHAは`t1-negative-restoration.json`。最終source SHAと一致する。復元後に上記82/静的検査を実行した。

## 未結合の穴
actual display Broker/owner/view/Preferences/body/journal/HTTP-WSはT2〜T6。fixed renderer/served Vue/実SDK全display結合は03/04/親。正式外部起動確認とfresh finalはこの子のtest/reviewで行う。正式資源測定/他OSを受入済みとはしない。
