# 決定記録

## D1: 全体scopeを減らさず共通依存producerを先行
利用者の全機能native化/autonomous継続指示による新work。fullを採用し、T7残operator/task.prompt/desktopの前提となる固定PJサービス（上位T8の一部）を先行する。上位T8はT7全完了後に完了判定し、残機能を除外/完了扱いにしない。T7 server task familyは690b0b2で受入済み。新規remote接続を先に仮実装したり、provider不在の機能を告知したりしない。今回は最初の共通PJファイルproducerと最小Web導線に限定し、Git/remote残は次workへ継続する。branch維持、途中push/PR無し。

## D2: 読取deadlineとAC対応の表記
Design R1のreadonly timeout指摘は504/file_timeoutと検査済みsoft部分結果に分離しR2zero。親tasks coverage初回でinline AC対応が機械検出されずdesign0/12だったため、同じ対応をCLIが認識する1ID1行の箇条書きに整えた（途中のtable表記も機械検出されなかった）。scope/API/値/意味は変更していない。上流doccheck上限をresetせず、後続cross/finalで整合を確認する。

## D3: 最大pathのJSON envelope予算
01/T3で4096byte pathのquoteがJSONで2倍になるため、small request/status/scopeの8KiBではID/field分が足りず16KiBへ最小拡大した。3MiB+16KiBのtext envelopeと個別上限/件数/depth/nodesは不変更。taskcheck/cross/finalで新budgetを点検し、上流doccheck上限をresetしない。

## D4: 親の結合testを追加し、期待値の誤記はtest工程で訂正する
- 背景: 全子完了後、actual Sourceの無関係なworkspace更新とnormal restartをserved Vueまで通す結合2caseを追加した。初回restart caseはerror envelopeをflatと誤記し、actual HTTP/files.rs:100とweb/files.ts:95のcurrent nested契約に対して失敗した。
- 決定: parent testの新しい期待値だけをcurrent error.codeへ訂正する。子のproduct code/design/承認済みcodecは変更せず、test工程で追加したtestの誤りとしてrawを保持する。productの不具合が出た場合は該当子codingへ正式差し戻す。
- 理由 / 代替案: 親はcodingを持たず、新規testの正しい契約への訂正で子の全承認を無効化しない。許容shapeを緩めずexact nested DTOを要求する。正常restartの旧scope/ticket拒否は互換読込や移行処理ではない。
- 影響: 全12ACの既存子証拠と、追加のactual結合2case/committed外部smoke/cross/fresh finalを親で照合する。上位scope/他OS/性能の未完了は維持する。

## D5: 履歴維持のlocal deliver後も上位残作業を継続する
- 背景: 全3子と親cross/freshfinal・committed外部起動の受入が完了した。利用者はtaskごとのlocal commit、全task完了時だけ履歴をそのままpush、確認不要の間は停止しない方針を指定している。
- 決定: このfamilyをlocal deliverし、同じfeature branchのcommit履歴を維持して次の依存producerへ進む。途中push/PRを行わず、remote未設定の確認も上位最終着地まで持ち越す。
- 理由 / 代替案: skillの既定PR停止/都度確認より利用者の明示済み方針を優先する。既存task commitをsquash/rebaseしない。tracker none/backlog刻印無しであり、上位T8は済んだPJfile部分だけ進捗へ反映し全体完了にしない。
- 影響: 製品規模はfamily開始直前dd90c185からの差分（.aidev除外）で計測する。上位T7のoperator/task.prompt/desktopとT8以降・otherOS/正式性能を残して継続する。
