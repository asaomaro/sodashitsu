# 決定記録

## D1: 親producer境界を継承し、正式確認をtest/reviewで消化する
- 背景: 親の全13ACと4子境界/直列依存が確定している。01-coreは現在wire/modelとhostの弱い/同期接点だけを提供する。
- 決定: T1〜T5を重要taskcheck後に各local commit、T6はtest/reviewで消化しcoding承認時は未チェックでよい。実server/SDK/screen/rendererの結合はこの子で受入しない。
- 理由/影響: root実装/一次照合・別context doccheck/taskcheck/cross/fresh finalを維持し、mockの単独契約を実機能と偽らない。review後は02へ自動前進し、途中push/PRをしない。

## D2: T1のJSON型を標準値として保持しbrowser境界を明示する
- 背景: T1のDataはi64/u64を正確に保持する。追加のconsumer照合が必要になり、rootがNode SDK json.mjs（Node専用util/Bufferを使う）とVue protocol.tsを直読した（unplanned lookup 1）。既存Vueのsafe-integer検査を緩めるとPTY/metadataにも影響する。
- 決定: coreは正確な標準JSONを維持し、consumer send envelopeはdata_json文字列とする。frameで標準JSON.parseのreviver sourceを使ってunsafe integer lexemeをBigIntへ復元する。floatはNumber、未対応はunsupportedであり精度を落とすfallbackを作らない。
- 根拠/影響: rootが[ECMAScript InternalizeJSONProperty](https://tc39.es/ecma262/multipage/structured-data.html#sec-internalizejsonproperty)のsource生成とreviver第3引数を直読し、Chromium153でu64::MAX/i64::MIN/f64/-0の小試作を確認した。designへencoded envelope予算と表現を明記、実結合は02〜04/親で検証する。JS quirk互換や旧readerは導入しない。workspace dependencyはhostが実際に使うT5で追加し、T1では未使用の警告を残さない。

## D3: 有効な現在要求だけをrateへ計上し、実配送の結果と分ける
- 背景: 未知name/ownerでmapを増やすと有限性が崩れる。coreには実renderer/transportが存在しない。
- 決定: Modelの固定run枠にbucketを保持し、現在owner/format/対象/容量/UUID生成まで通ったsetと現在scriptへのsend準備で計上する。setの件数とbyteは原子的にdebitし、不正・容量・entropyの失敗では消費しない。接続のaction bucketは実Brokerがlease寿命で保持する。
- 影響: pure準備結果へqueued件数や実配送成功のstubを置かない。後続Brokerが実queue受付数を返し、current guard内でtransportへ渡す。既存容量試験にはrate境界とは独立した有限仮想時刻を使う。

## D4: Controller経由のsnapshot公開は初期bootstrapと生存期間に限定する
- 背景: 弱いlinkがworkerのShared参照だけで生存し続ける場合にも、停止や最後の利用者解放後に復活させてはならない。開始前にHubの初期snapshotを公開する経路は必要。
- 決定: linkはWeakと実user数を検査し、本Controllerと同じShared処理へ委譲する。Controller向けsnapshot公開はRegistryの同一lockでepoch0 bootstrapまたは生存を要求する。純粋Registry.publishの用途は維持する。
- 影響: 実再開は既存startが新epochを開く。owned_eventは既存Authority callbackからの再入deadlockを避け、Registryを再lockしない。mailbox受付と最終配送を区別し、後続T5のcurrent target検査を実transport受付直前に置く。

## D5: callbackの実受付結果だけを配送成功とする
- 背景: object-safe Portsは同期FnMut接点を使う。実装漏れや誤った複数回呼出しでも、本来のtransport cutoffを変えてはならない。
- 決定: callbackの初回結果をpumpが保持し、以後同じ結果を返して実transportを再呼出ししない。providerの申告だけでは受付とせず、一度も呼ばれなければstaleとして当該actionを捨てる。
- 影響: actual providerはRegistry→document→Model内で現在targetを照合する。既存queue/OS pipe受付以後を遡及消去する保証は追加しない。

## D6: T5の追加探索は既存テスト配置と登録allowの定義の2回
- 背景: 想定したcontroller_ports.rsは存在せず、OwnedEventの専用testはports.rs内へ新設した。またregistrationは単一fileでなくmoduleだった。
- 決定: rootが現物の配置とregistration/mod.rsのScriptHtml定義を直読し、current fixtureの登録allowとModel owner許可を揃えた。
- 影響: T1の1回と合わせcoding unplanned_lookups=3。機能境界/子分割は変更しない。

## D7: 正式review R1のbidi制御漏れを現在Title検査へ補う
- 背景: fresh reviewerがU+061C/U+200E/U+200Fの拒否漏れを指摘した。rootが[Unicode 17.0 PropList](https://www.unicode.org/Public/17.0.0/ucd/PropList.txt)のBidi_Control節を直読し、全12文字の集合と照合した（追加一次探索1回、累計unplanned_lookups=4）。
- 決定: 既存のTitle predicateだけに3文字を補い、全12文字を直接Title/current Commandから拒否する回帰testを追加する。通常のアラビア語/ヘブライ語とjoin controlは許す。
- 影響: review→codingへ正規に差し戻し、test/coding承認を取り消した。T1の既存2回目の点検枠で修正を点検し、新たな偽taskや上限resetは作らない。coreは36 uniqueへ増え、実host76と合わせた正式uniqueは再確認後112となる。
