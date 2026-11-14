# 決定記録

## D1: 有限の直列操作と独立した同期失効
- 背景: research F1/F3/F8。stopが設定/handler待ちやcommand queueの後ろになると停止後spawnを防げない。
- 決定: controller操作はtry-admission1件（busyを返す）、短い同期mutexでepoch/run権限を保持し、stop/snapshot更新はその独立入口で即時失効する。Linux spawnは内部同期入口を作り、最終検査→spawn→run登録を同じcritical sectionで行う。既存public async APIは維持する。
- 理由 / 代替案: 常駐actorの無制限chainやawait中mutex保持を避ける。上位はBusyならまとめて再試行する。user確認が要る製品方針変更ではなく、承認済みの安全/軽量制約の具体化。
- 影響: design/architectureでlock順と所有を固定。外向きFIFOを無制限に溜めない。

## D2: closingを含む実子32枠、有限処理workerと期限
- 背景: 原典active32のほかclosing Setはrapid restartで増え得る。Rustの追加拒否を隠さず軽量な資源予算を守る。
- 決定: 実子はactive+closing32、operation IO pool2とrequest処理pool2。request/ports処理は2秒の期限、超過/Busy/未確定処理は権限失効と停止で増殖を防ぐ。既存input/outbox/transport枠は維持。
- 理由 / 代替案: closingを無限に増やしてactive32だけを主張しない。handlerをasync event loop内で無制限に処理しない。OS syscallやtrusted synchronous portは強制abortできず、終了までworker枠を保持する。
- 影響: 原典より保守的な拒否（短時間の再起動待ち/処理期限）としてdocs/testに明記。性能改善率を推測しない。

## D3: service portsの操作時権限と実装済み機能だけの広告
- 背景: domain/display/tasks等は親T8以降で移植する。controllerだけでservice本体を実装済みと偽装しない。
- 決定: 信頼されたRust Portsへsession/機能/handler/所有資源closeを接続し、Authorityでrunとpaneを副作用直前に同期再検証する。async portはawait後もAuthorityのguardを通す契約。helloにはそのportが提供するmethodsだけ載せる。
- 理由 / 代替案: 旧serverのmockを製品機能として公開せず、後続adapterが安全に結線できる境界にする。
- 影響: 実Node/native fixtureは認可と寿命/往復を実動検証し、service完全移植とは分ける。

## D4: 未確定write追跡の予約と全体の保持枠
- 背景: design doccheck round1 should1はPending slot満杯時の次write受付が未定義と指摘。rootはlastLogとmailboxのrun別保持が全体で増える点も確認した。
- 決定: write開始前に追跡slot1を予約し、Pending/取消/timeoutはsettlement/結果回収まで保持、次writeはBusy、新規起動は全体保留。mailboxは全run共有8MiB、終了logは全体32件/8MiBのLRU、panes待ちはdirty flagとする。
- 理由 / 代替案: 未確定writeのmonitorを捨てず、実行数を掛けたpayload保持を抑える。log evictionは既存droppedへ加算し制約を隠さない。
- 影響: design補足として再点検、architecture/tasksへ反映。原典より保守的な保持/拒否であることをdocsへ引き継ぐ。

## D5: 単一controller結合を段階commitで実装
- 背景: authority/read/spawn/pump/actionsの所有不変条件は共同検証を要するが、製品範囲は約25fileでservice本体を含めない。
- 決定: 不可分の一つのworkを7タスクの直列commitにする。T1–T5はtaskcheck、T6はcross/final、T7は検証工程のみ。
- 理由 / 代替案: 小さな公開境界ごと別workへ増殖させず、実controllerの結線を今回完了する。独立して移植可能なservice/packageは親の次workへ保つ。
- 影響: local task履歴を保持し、全体完了前のpush/PRを行わない。

## D6: 原典抽出harnessの依存漏れをテスト失敗から訂正
- 背景: T1初回比較で原典exit100件が全てrunningを維持し、Rustのexited/backoffと不一致。rootが原典finishRunを再読し、wrapperがpluginOperations.stoppedを供給しておらず原典onExitのcatchで処理が途中終了していたことを確認した。
- 決定: 原典bodyは不変のままfixed pluginOperations.stoppedを供給し、wrapperのnoteを収集して「extension exit handling failed」が無いことをassertする。fixtureを再採取する。
- 理由 / 代替案: 誤ったharness結果へ製品状態遷移を合わせない。原典に異常が無い経路の比較を成立させる。
- 影響: 初回不一致の生出力をt1-initial-fixture-failure.txtへ保存。製品bug修正ではなくoracle依存補正。dates1032ケースも原典Node Dateから追加。

## D7: bounded readの分類とpruneの保存責務
- 背景: T2はread/desired/再確認を実装し、mutating actionsとPending追跡はT5で一緒に完成させる。
- 決定: Pass.effective_desiredはtransientでも既存projectの承認失効を独立適用する。root pruneの候補検出はT2、実際のapproved-only保存/再readはT5の単一write slot経由にする。project file readsも共通pool2に合わせ2つずつ進める。
- 理由 / 代替案: read helperの中に結果追跡の無い保存を作らず、Busy/timeoutを確定rootなしや確定設定としてcacheしない。file数が多いと全体passは各file2秒の複数batchになるが、stop/epoch失効は独立する。
- 影響: T2modelにwatch通知を加え、stop/invalid中read futureを破棄してcommon operationを取消す。persist Kindのvariant位置がアンカーになかったためerror.rsを検索/直読（unplanned lookup1）。

## D8: 確定disabled破損とroot探索失敗を保守的に優先
- 背景: T2 taskcheck round1 must1/should1。effective_desiredはtransient時に確定StateLoad::Failも捨てており、force root失敗はsaw_timeoutにしか反映しなかった。
- 決定: StateLoad::Failが確定したpassは他のreadがtransientでも全disabledを適用する。State自体がtimeout/Busyならこの印を立てず現実行維持。root解決失敗は旧bindingを既存scope用に保持してもtransientにし新規起動を見送る。
- 理由 / 代替案: 原典reconcileのtransient早期returnは組合せState破損を維持するが、Rust側では要件のfailclosedを保守的に優先する。root再検証に失敗した状態で新しいcommandを起動しない。
- 影響: 原典との保守的な追加拒否としてdocsへ記す。2ケースのfix-only revertでそれぞれ失敗し、negative-transient-disabled.txtを保存、cmp復旧後files9/model8tests pass。designの確定StateLoad::Fail/期限切れ新規見送りを具体化。
