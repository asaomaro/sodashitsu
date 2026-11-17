# 判断記録

## D1: current DTOをCore正典にする
親のscope/contractを継承。artifact Id/RelativePathを再利用し、unchecked Deserializeを足さない。Statusは必須nullable/enum/成功時paneとrun/effect/cancel整合を検査。実Ownerのないcurrent値だけで認可成功としない。

## D2: workspace依存のconsumerは後続で接続する
T1ではworkspace member/lockを追加し、未使用のworkspace dependency entryは作らない。server/SDK consumerのtaskでpath workspace依存を実際に使う時点で登録する。警告抑制を追加しない。
