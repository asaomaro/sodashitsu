# 決定記録

## D1: 凍結したcontract producerを四実装taskと正式確認で進める
- 背景: 親の12AC/design/architectureと5子境界が独立点検/承認済み。01はpure値とtyped host接点だけで、domain新binding/実API/Vueを受入しない。
- 決定: T1 strict登録/返答、T2 immutable AppCall、T3 admitted宣言、T4 typed owned event/pumpをrootが直列実装し重要taskcheck/negative/local commitする。T5はtest/reviewの確認taskなのでcoding承認時未チェックでよくtaskcheck件数に加えない。
- 影響: current app featureは実routerが揃う03まで広告しない。未提供hookはStaleで拒否し、fake成功を置かない。純粋型のfrom_valueは認可証明ではない。子formal scoped/committed外部smoke/fresh final後に02へ自動前進し、途中push/PR無し。
