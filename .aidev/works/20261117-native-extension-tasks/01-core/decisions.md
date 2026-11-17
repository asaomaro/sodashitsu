# 判断記録

## D1: current DTOをCore正典にする
親のscope/contractを継承。artifact Id/RelativePathを再利用し、unchecked Deserializeを足さない。Statusは必須nullable/enum/成功時paneとrun/effect/cancel整合を検査。実Ownerのないcurrent値だけで認可成功としない。

## D2: workspace依存のconsumerは後続で接続する
T1ではworkspace member/lockを追加し、未使用のworkspace dependency entryは作らない。server/SDK consumerのtaskでpath workspace依存を実際に使う時点で登録する。警告抑制を追加しない。

## D3: snapshotとcwdを同じproject inodeへ結ぶ
Core project_identity値をdirectory pinへ照合し、root A→B→Aで別rootのsnapshotを元cwdへ持ち込まない。read完了後はsnapshotを正とし、指示path変更は再読しない。cwd leaseはInitialLaunchへmoveするopaque型にしClone/Debugを実装しない。IO active2/queue8はactual blocking作業が最後まで計上される。

## D4: 保存effectとcleanupを独立して扱う
persistのactual SettlementはTargetEffect::Noneでもcleanup_failedを保持する。最初のDTOのglobal連動拒否は過剰制約だったので削除し、failed/unknown/cancelledへ実cleanupを伝えられるよう修正。ready/queued/committed/startedの成功条件は厳密なまま。T1追加roundで修正差分を独立点検し、後続Hubで失敗結果をsuccessへ丸めない。
