# 決定記録

## D1: 親のproducer境界を継承する
子の再分割/scope拡張なし。T5はtest/review工程で消化し、coding承認時は未チェックでよい。T1–T4の独立点検とcrossは別に実施する。各task local commitと新規fileの明示stageは利用者承認済みで、conventional-commitの都度確認/tracked限定より優先する。

## D2: T2の追加一次照合
directory列挙でnix 0.31.3のdir.rs APIをroot直読、独立openatのstreamを使用する。初回compileでdir feature未指定を検知し、同版lib.rsのfeatureゲートを直読してpersistのnix featureへdirを追加した（unplanned lookup 1）。準備fileの上限8MiB/列挙上限1024、通常登録の一回commitは維持する。Outcome::Cancelledはsettlementそのものではなくmonitorなので、開発中のtest型誤りをsettled().awaitへ訂正した。store-only lib testの既存test-only helper警告は、製品変更で抑制せず通常all-features clippyで確認する。
