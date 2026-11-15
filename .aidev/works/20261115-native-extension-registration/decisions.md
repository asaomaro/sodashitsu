# 決定記録

## D1: 恒久的native coreと全consumer結線を別leafへ分ける
- 背景: 登録/承認/IO/起動の全型を一度に置換すると数十file超となる。
- 決定: 新規registration coreは旧型へ委譲せず独立実装し、その後native承認modelと全consumerの直接切替で旧config/approval/launchを削除する。
- 理由 / 代替案: 一時adapterを避けて新coreを独立検証し、review差分を小さくする。旧moduleが消えたと早期宣言しない。
- 影響: native親T2は未完了、leaf deliver後も次の承認・結線へ継続する。

## D2: T3は後続工程で消化
- 決定: coding承認はtasks_done=2、外部smoke/fresh final/local deliverはtest/review/deliverで実行する。

## D3: optionalのnull対象を明文化
- 背景: design doccheck R1 should1でOption fieldとdefault fieldのnull受理範囲が不明確と指摘。
- 決定: Optionだけmissing/nullをNoneへ、他のdefault fieldはmissingだけdefault、null拒否。canonical Optionはnullで出力し、空descriptionは保持。
- 影響: 型/正負試験の期待値を明確化。旧aliasや空文字の旧正規化を導入しない。
