# 調査: 拡張host controller

## 調査の問い / 一次照合の範囲
Q1: 起動/reconcile/停止の認可と非同期世代。Q2: scope/panes/ownedのports。Q3: backoff/timeout/容量。Q4: 既存Rust部品の接続と有限worker。
rootが固定原典176b20258b2082fa92b70abebc07e08e3023caefを直読。hashと現在Rust20d6374の接続先はresearch-sources.json。原典tracked clean、server entrypoint/実command/稼働stateは触らない。charterなし。UI変更なし。

## 判明した事実
- F1: 原典ExtensionHost.ts:954 startOneが唯一spawn。desired eligible/未起動/32枠→設定再読+digest→project approval再読一致→state再読→stop/epoch/run/枠再確認。1027以降登録までawaitなし。config読み直しでcommandが変われば起動せず再reconcile。ExtensionHost.test.ts:109/128/150が変更/stop/stop-start競合を検証。
- F2: 原典reconcile:776–952。user read→root完成表→project read→state→approval。config/state timeoutは現状維持/新規見送り。enforceApprovals:729はその間もproject承認失効を停止。破損configはそのfile0件、破損disabledは全無効。project root32、file16、active32（protocol/extension.ts:20–24）。同じdigest/runningを保ち、次順位のため追い出さない。
- F3: 原典stop:442–467はstopped/epoch++→timer取消→finishRun→process stop並列。finishRun:1183はrunId一致時のみ所有資源失効/runs削除→closing、settledでclosing削除。onExit:1206は古いrunならlastExitの同じidのcode/signalだけ更新。asyncサービス応答もcurrent runId確認（1040–1100）。
- F4: onExit正常reason exitedは再起動なし。他はuptime>=60000でfailures1、短い異常は+1、5以上failed、未満はmin(60000,1000*2^(failures-1))。reload:600はfailed/exited記録削除、手動restart:614は停止/回数reset/認可再検査。afterPass:376はtimeoutの5秒後再読を連続3回まで、成功passで回数0。
- F5: defaultInScope:293はhasPane必須、user全pane/projectはcommandContextのworkspaceとsnapshotに存在・workspaceFolderKeyがcache一致・canonical root一致。workspaceFolderKey:197はJSON([!!projectDir,projectDir??cwd])。resolveRoots:667は2並列/各2秒/全体5秒、完成map後公開、不明結果をnullcacheしない。場所変更時は直ちに旧scope削除、workspace.closedも同期削除（start受け手:401）。
- F6: panesFor:1258はpane順にtab/wsを結びscope内のみ、plugin anchor/view情報を付加。sendPanes:1277は同JSONなら省略しext.panes coalesce。reviewScope:1297はイベントに頼らず2秒ごと所有paneを確認。onOwned:1317は範囲外actionを捨て、closedはpane_closed維持/その他out_of_scopeへ、microtask後に所有資源close。hello→panes順はstartOne:1110とtest:17。ExtensionApi.ts:87 helloはidentity/allow/onUnresponsiveとmethods/events/display/extLimitsを含む。service methodsはports移植後のみ広告する必要がある。
- F7: decide:1133/setEnabled:641/revoke:1152はscreen限定。decideはpending/denied projectと一致digestのみ、staleはextension_stale。disabled保存成功時は設定再読timeoutでも対象を必ず止める。保存完了後再reconcile。現RuststoreはPendingWrite/Unknown/cleanupを表す（store/mod.rs WriteOutcome）ので成功前起動を避ける必要がある。
- F8: 現Rustprocess/linux.rs:66 spawnはasync宣言だがbodyにawaitなし。cmd.spawn→group guard→bounded channels/tasks→Process返却まで同一poll。publicspawn_limitedはこの関数をawaitするだけ。停止/起動のmutex critical sectionへ同期内部入口を追加できる。public async APIを維持できる。Processはrequest_stop/Completionを持つが独立StopHandleが未公開（process/mod.rs:175–215）。stdin保持枠512/8MiB、stdout64/8MiB+line reader、stderr256KiB、総rateはSharedInputで共有。IOpumpも16行/8msでyield（io.rs）。
- F9: launch.rs prepare_legacyは/bin/sh -cを保持、prepare_native/prepare_javascriptは明示実行。schema commandはUTF16、Linux実行へstrictUTF8変換が必要。node resolverのfilesystem検査はsyncなので有限blocking poolで準備すべき。legacy commandをshell分解してNode専用と誤認しない。native manifest2の設定統合は親T5へ残す。
- F10: commonpersist OperationPoolは既定2、try admission/no queue、timeout/drop後もworker終了までslot保持、Context !Send/!Sync、catch panic。ConfigStore/ApprovalStore/StateStoreへ同一poolを渡せる。loadはOperation<domain result>、waitのFinished以外やBusyは確定readと扱えない。State/Approvalのis_writingで未確定writeを認可へ使わない。別instance stateにはsession単一writer前提がある。
- F11: capture-controller.mjsはAST method bodyを無変更/型消去しfixed clock/store/process/snapshot portsで実行。controller.jsonはexit100、gate28、scope36、retry20を原典から取得。実command実行なし、wrapperとmethod/hashを記録。gateのuser approval-missingはuserには無関係、already-runningは同じrunを維持。stop-during-readはpromise中epochを変更してspawnなしを検証。
- F12: `extLimits`は6項目（extension.ts:418）、event typesは8（335）。ExtensionRunState/ExitReasonは142–157。helloのmethodsはExtensionApi:81でallowに応じてservice集合を追加する。将来service portsへ全てを実装するまで、未実装操作を広告してはいけない。

## 影響範囲 / 実現性とリスク
protocol wire/既存storeは再実装せずcontrollerへ結ぶ。起動critical sectionとstop/run registryはshared同期失効が必要。await中mutexを保持してstopを待たせる構造はF1/F3に合わない。trusted service portsの副作用もscope/run guardで実行直前に再検証する契約が必要。停止不能syscall/同期serviceの強制abortは保証できず、worker自体の枠を保持して増殖を防ぐ。

## 実装アンカー
- A1: 新controller/{mod,model,lifecycle,authority}.rs。F1/F3/F4/F5とfixture/controller.json。process/mod.rs StopHandle、linux.rs spawn同期内部化。
- A2: 新controller/{files,reconcile}.rs。store/{config,root,approval,state,mod}.rs/operation.rs、F2/F7/F10。store/root.rs resolve_project_root(Context,Path,explicit)をpoolで使う。
- A3: 新controller/{runtime,pump,ports,wire}.rs。launch.rs prepare_legacy/native/javascript、process/mod.rs spawn_limited/OutputPacket/Completion、flow/{mod,outbox}.rs、logs.rs、request.rs、reply.rs、protocol/json_values。F6/F8/F9/F12。
- A4: 新controller/actions.rs。store WriteOutcome/is_writing、F7。既存tests/config_files.rs/approval_store.rs/state_store.rsで独立temp/poolの使い方を読む。
- A5: crates/extension-host/examples/controller_smoke.rs、src/bin/fixture.rs、fixtures/process/controller.mjs、scripts/smokeとsmoke_process.py、.aidev/config.yml、docs/compat.md/docs/migration/progress.md。現在json_boundary_smokeのlimited process/cleanupを起点にする。
- A6: 現work capture-controller.mjs/sourcehash、fixtures/extensions/controller.json、controller unit/integration tests（新規）。一次照合はroot、独立点検は内部契約だけ。

## 実装時の注意
raw/permit寿命をworker完了まで保つ。stopがIO/handler中でも返せる独立失効入口を持ち、古いepochを再有効化しない。awaitを跨ぐglobal mutex/無制限spawn/無制限command待機を作らない。project approval failclosedをconfig timeout現状維持の中へ混ぜない。scopeはrootだけでなくworkspace folder世代を比べる。opaque commandを診断/Debugへ出さない。

## designへの申し送り
controllerはbounded serialized operationと同期fence/run registry、別の有限IO/処理pool、明示したportsへ分けられる。closing processもadmissionへ数えるか、別途有限上限を設ける必要がある（原典active32だけを複製するとrapid restartでclosingが増え得る）。handlerの期限/取消は新たな保守的拒否として明示する。UUIDは既存getrandom0.4.3を直接optional利用してv4 bitsを設定でき、新しいJS runtime/UUID依存は不要。upstreamservice実装は親T8のport adapterへ残す。
