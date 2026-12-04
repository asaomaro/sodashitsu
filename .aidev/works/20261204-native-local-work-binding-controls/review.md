# 点検記録

## Requirements R1

CHECK: findings
FINDINGS: 2
- [should][conv:-] US2の価値に対応するAC2参照がない。AC2を追記して対応。
- [should][conv:-] 利用できない理由の表示が機能要件にあるが完了条件へ載っていない。AC1へ明記して対応。

## Requirements R2

CHECK: ok
FINDINGS: 0

Sol mediumの独立contextがrequirementsだけの内部一貫性を再点検し指摘0。rootが承認しresearchへ進む。

## Design内部点検 R1（Sol medium・別context）

- [should][conv:-] design「確認IDと受付」「エラー処理と所有」: 失効WSのpruneとlookupで404/409が曖昧 / 対応: lookup前pruneで既失効接続IDは404、元/PJ証明の不一致は409、受付後失効は公開段階に従うと明記。
- [should][conv:-] design AC3: link/権限拒否の期待値が本文に不足 / 対応: rootがmemory/directoryの原文を再読し、既存のowner/mode/no-link検査と有限応答、公開済みunknown優先を追記。

## Design内部点検 R2（Sol medium・別context）

CHECK: ok
FINDINGS: 0

- rootがdesign対応11/11と最小修正を照合。サーバーの所有/保存・CLI・TUIをまたぐためarchitectureを挟む。
