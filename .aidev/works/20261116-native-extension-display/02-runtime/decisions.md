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
