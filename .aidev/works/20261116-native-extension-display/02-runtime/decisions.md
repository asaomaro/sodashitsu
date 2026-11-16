# 決定記録

## D1: 親のruntime境界を継承し、正式確認はtest/reviewで消化する
- 背景: 01-coreの現在値/Model/weak link/guard/event producerは独立review済み。親の02境界はactual source/Broker/Preferences/HTTP-WSまでで、rendererは03が実体を提供する。
- 決定: T1〜T6を直列で実装・独立点検・各local commit、T7はtest/reviewで消化してcoding承認時は未チェックでよい。実service/保存/transportを結線し、存在しないassetや常時trueのgrantを作らない。
- 影響: 子の単独契約を実served frame/Vue/SDKの結合受入へ広げず、親へ穴を明示する。途中push/PRはせず、子review後も次のrendererへ自動前進する。

## D2: 停止中の受理済み保存はdocument完了まで保持する
- 背景: 実IOを止めた既存終了testが、保存後に既に停止したControllerへ同期公開してPersistenceとなる退行を捕捉した。
- 決定: Source.publishは実ClientsのStopping状態に限って、閉じたscopeへの公開失敗後も保存済みdocumentの完了を反映する。Running/Faultでは拒否し、ControllerLink自体の停止後拒否を緩めない。
- 影響: Stateだけが保存後publishを呼び、全grantが閉じる通常終了時のaccepted intentを失わない。旧保存/初回移行のfallbackではない。実IO/leaseの既存testと一箇所負対照で確認する。

## D3: Hostの旧内部watch専用fixtureを除き、正規Busyを試験で区別する
- 背景: watchへ未通知で新documentを入れ、Reloadでscope公開する旧試験は、Sourceを唯一のpublisherとする現在構造では作れない。また既存registration fixtureが初期maintenance競合のBusyを必ず成功と誤認していた。
- 決定: 旧watch専用試験をactual run scopeがwatch処理前に同期失効する契約へ置換する。登録試験ではterminal Busy/effect noneを確認した場合だけ別known IDの新しい試験操作を作り、queued readのBusyはread-only再確認する。製品にはretryを追加しない。
- 影響: 無関係fixtureの負荷はtest-threads4へ制限し、実試験内の並行性/実grant/IO/Node-Rust実子は保持する。同IDやuncertainを再送して成功に見せない。

## D4: T1追加探索は別moduleのHost fixtureとmaintenance admissionの2回
- 背景: Host::ownのfixtureはextensions/tests配下にも存在した。Busyの判別にはrootがControllerのmaintain_once/maintenance_pass/operations admissionを直読した。
- 決定: 現行Sourceの引数へ全fixtureを直接更新し、既存の正常なBusyをfixtureで明示する。
- 影響: coding unplanned_lookups=2（本子の現在累計）。scope/上流の割れ目は変えない。

## D5: T2は実CRUD、sendの公開はT3の実recipient queue受付と同時に行う
- 背景: T2時点では実view/recipient queueがまだ存在せず、send成功をstubで返してはならない。T3が実queue/readiness/件数を所有することは親の凍結境界と同じ。
- 決定: T2では実Modelへつながるset/list/close/featuresだけを広告し、未実装sendは広告しない。T3で現在allowに従うsend methodと実recipient queueへの受付を一緒に追加する。登録allowとscript policyを分ける最終契約は変えない。
- 影響: 子の中の実装順を明確化するだけで、親02のscope/APIや01のproducer契約を変更しない。renderer数0は本当に購読がない現在状態を示し、固定assetやJS実行済みの成功を装わない。

## D6: 公開中fenceでRegistryとdocumentの過渡期を拒否する
- 背景: pumpはRegistry guardを持ってproviderへ入るため、providerからAuthorityを再lockできない。current documentだけを読むと、Registry更新後/document write前の短い間に、user scopeの操作が古いdocumentを使い得る。
- 決定: Sourceは唯一の同期publisherがRegistryへ入る前からdocument write後までpublishingを立て、with_currentは同じArcでも公開中なら拒否する。RAIIで全return経路を解除する。実Registry guardを別threadで保持し、実公開を止めた状態で旧documentを使うcallbackが拒否されることを確認する。
- 影響: Registry→document→Modelの順を維持し、providerがRegistryを再lockせず整合したSourceを使える。workerは正常なSource Conflictを1ms後の再観測へ回し、障害と誤認しない。これは現在の生存期間のfenceで、旧reader/互換処理ではない。

## D7: Modelだけを本文/metadataの真実とし、Brokerは有限Target indexを持つ
- 背景: pure Modelの公開listはextension owner/pane単位。画面とcleanupには現在targetの有限な一覧が必要だが、本文やmetadataを別保存して真実を二重化してはならない。
- 決定: BrokerはID→検査済みTargetのindexだけをModelと同じlockで更新し、metadataはModel.observeから取得する。closed処理は一致するversionだけindexから外す。内容は複製せず、一時snapshotは同lock内で即解放する。
- 影響: current64面のindexをTTL/pane/owner/policy回収と同時に取り除く。任意nameのmapを追加しない。index回収の保護を外す負対照で余分なtargetが残ることを実際に検出した。

## D8: T2追加探索はrequest API・過渡期fence・実peerの広告の3回
- 背景: requestは想定したdirectoryではなくrequest.rsの公開APIだった。provider側の再lock禁止とsourceの過渡期の照合、および既存Rust/Node server fixtureがNoServicesだけを前提としていたため追加読解が必要になった。
- 決定: rootが現物を直読し、正しい公開Requestを使い、Source fenceを補い、server fixtureだけを現在の実CRUD広告へ更新した。standalone controller NoServices fixtureは変更しない。
- 影響: 本子coding unplanned_lookups現在累計5（T1=2/T2=3）。追加依存はruntime featureだけでauth-only minimalを保つ。

## D9: 実接続leaseの有限queueと最後の同期受付をT3のproducerとする
- 背景: queue成功数と実JS実行は異なる。metadataは複数ownerを含むため、各ownerを別々に検査してから送るだけでは停止との隙間が残る。
- 決定: physical WSの開始時にactual ConnectionGrantのViewLeaseを一つ所有し、購読置換/解除でActionRateを作り直さない。native wireはpane_idsと5bool capabilities、frameはsubscription/pane_id/id/version/state、ACKはsubscription/message_idをstrictに読む。metadata eventはdisplays_changed、data eventはdisplay_messageとしdata_jsonへ正確なnative JSON文字列を入れる。16枠/256KiBは送信済みactiveも数え、metadata latest128KiBとは公平な一窓で交互に送る。送信済み無効データは本文を解放してACKまでcreditを持つ。
- 理由 / 代替案: Model以外へ本文を二重保存せず、最後の同期transport受付でAuthority→現在Source→Model→actual grant/readyを検査する。metadata用に同一実Registryの最大64bindingを一つのguardで照合する限定APIと、同じguard内でscope pane IDを参照するAPIを追加する。prepared tokenは作者データを持たず、metadata fenceのdocumentもWeakとする。検査後にawaitして無条件送信する方法は採用しない。
- 影響: T3は送信producer/leaseを実装し、HTTPとWS consumerは予定どおりT5/T6で接続する。その間だけ未使用producerを明示したlint expectationを置き、consumer接続時に除く。display.sendはscript-html許可のrunだけ広告し、実prepared recipient queueの受付件数だけを返す。T3 service試験のpolicy直接設定をdisk Preferences受入と呼ばない。

## D10: T3の追加読解はnative authとAuthorityの実定義の2回
- 背景: 実grantを作るfixtureのauth Commandはstate.rsにあり、Authorityの定義は想定した専用fileではなくmodel.rsだった。
- 決定: rootが現物を読み、実auth login/Clients.registerと単一Registry guardに直接接続する。固定session/真値の権限fixtureは追加しない。
- 影響: coding unplanned_lookups現在累計7（T1=2/T2=3/T3=2）。親のscope/子の凍結境界は維持する。
