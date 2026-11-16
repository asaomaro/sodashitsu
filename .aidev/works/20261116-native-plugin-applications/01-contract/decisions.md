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
