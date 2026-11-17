# 決定記録

## D1: 全体scopeを減らさず共通依存producerを先行
利用者の全機能native化/autonomous継続指示による新work。fullを採用し、T7残operator/task.prompt/desktopの前提となる固定PJサービス（上位T8の一部）を先行する。上位T8はT7全完了後に完了判定し、残機能を除外/完了扱いにしない。T7 server task familyは690b0b2で受入済み。新規remote接続を先に仮実装したり、provider不在の機能を告知したりしない。今回は最初の共通PJファイルproducerと最小Web導線に限定し、Git/remote残は次workへ継続する。branch維持、途中push/PR無し。

## D2: 読取deadlineとAC対応の表記
Design R1のreadonly timeout指摘は504/file_timeoutと検査済みsoft部分結果に分離しR2zero。親tasks coverage初回でinline AC対応が機械検出されずdesign0/12だったため、同じ対応をCLIが認識する1ID1行の箇条書きに整えた（途中のtable表記も機械検出されなかった）。scope/API/値/意味は変更していない。上流doccheck上限をresetせず、後続cross/finalで整合を確認する。

## D3: 最大pathのJSON envelope予算
01/T3で4096byte pathのquoteがJSONで2倍になるため、small request/status/scopeの8KiBではID/field分が足りず16KiBへ最小拡大した。3MiB+16KiBのtext envelopeと個別上限/件数/depth/nodesは不変更。taskcheck/cross/finalで新budgetを点検し、上流doccheck上限をresetしない。
