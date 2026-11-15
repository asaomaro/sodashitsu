# 決定記録

## D1: RPC切替直後に未使用の旧正規化を物理削除
- 背景: native RPCが全consumerを直接切替済み。
- 決定: configに先行して、独立に検証できる旧json_valuesの撤去だけを小さなleafで完了する。
- 理由 / 代替案: 削除可能な互換部品を残さず、config/承認の大きな変更へ混ぜない。
- 影響: raw_jsonの全consumer整理とconfigは次work。親T2は未完了。

## D2: 最終taskをtest/review/deliverで消化
- 決定: codingは2task完了で承認、外部smoke/final/local deliverはT3で記録し次configへ継続。
