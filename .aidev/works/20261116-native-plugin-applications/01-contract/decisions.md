# 決定記録

## D1: 凍結したcontract producerを四実装taskと正式確認で進める
- 背景: 親の12AC/design/architectureと5子境界が独立点検/承認済み。01はpure値とtyped host接点だけで、domain新binding/実API/Vueを受入しない。
- 決定: T1 strict登録/返答、T2 immutable AppCall、T3 admitted宣言、T4 typed owned event/pumpをrootが直列実装し重要taskcheck/negative/local commitする。T5はtest/reviewの確認taskなのでcoding承認時未チェックでよくtaskcheck件数に加えない。
- 影響: current app featureは実routerが揃う03まで広告しない。未提供hookはStaleで拒否し、fake成功を置かない。純粋型のfrom_valueは認可証明ではない。子formal scoped/committed外部smoke/fresh final後に02へ自動前進し、途中push/PR無し。

## D2: params予算とAppCall envelopeの付加予算を分ける
- 決定: paramsは64KiB/8depth/4096nodeのまま、escaped key最大2048byteと6UUID/固定fieldの余白を別枠としてenvelopeを70KiB/9depth/4128nodeにする。target単独は5120byte/2depth/16node。合法な最大params+escaped keyが外側の偶然の64KiBで拒否されないことを実encode/parseで確認した。hostの既存display64KiBは緩めず、T4のtyped AppCallだけへ新予算を適用する。
- 補足: Cargo workspaceのapps依存はT4のhost接続まで未使用warningが一時的に出る。source clippy -Dwarningsと各検証は成功。unused既存server fixture warningと同様、無関係なcode変更で隠さない。

## D3: typed AppCall metadataと失効時の未送信通知を分ける
- 決定: OwnedEvent内部をDisplay/AppCallに分け、既存Displayの全guard/64KiB/closed再構成を保つ。AppCallはvalidated AppCallからだけ構成し70KiB枠、実run/key/pane guardと未接続時Staleの新hookを使う。providerのAcceptedだけでは成功とせず実send結果を採る。Registry guard外のapp_call_not_sentで未送信の同一immutable IDだけを回収する接点を置き、03のmodel/journalが実意味を担当する。
- 検証: libのtrusted provider単独契約に加え、actual Controller/default registered Python NDJSON peer/weak linkで64KiB超とu64max/実send印→返答/stop-reapを確認した。これはSDK/実App Broker/Doc/grant/API/Vueの受入ではなく、後続と親へ残す。新host依存接続によりT1の一時unused workspace warningも解消。

## D4: crossで見つかった既存flowのmetadata退避穴をT6で閉じる
- 背景: cross R1 must1。typed AppCallがDroppable outboxの容量退避/新規Droppedで消え、ScopeMetaのDropだけではproviderへ未送信IDを伝えない。T4のFull再試行/実回収の契約と矛盾した。source anchor外のflow/outbox.rsまで追加探索1（子累計1）。
- 決定: 同じ凍結scopeの回収欠陥としてT6を追加し、generic TaggedOutboxへmetadata所有を即通知する投入APIを加える。既存APIは従来どおりdropし、pumpの全投入をobserver付きhelperへ揃える。observerでAppCallの同じID/固定targetだけを通知し、wire textやdataは渡さない。成功ackとは区別しcallbackはRegistry/Mailbox guard外。別pending配列/無限queue/OS thread callbackを作らない。
- 影響: 変更前2named FAILED、失効/容量/成功ackの単独回帰・負対照/実rebuild/exact復元、重要taskcheck/local commitとcross R2を行う。親/actual Broker/Doc/API等の未結合穴は維持する。

- D4追記: Full再試行は所有queueに残る同eventだけ。容量による退避/投入拒否は同IDの明示的な未送信終端として直ちに通知し、送信済/作者完了とは区別する。共通helperを経るのは初期hello後の全投入（Panes更新/mailbox/作者reply/失効reply/closed再構成）。observerは保持用queueを持たず、metadataだけを移譲しwire本文を渡さない。
