# 検証記録: 継続端末

## T1
継続long testはreleaseで64MiB超/100万feed超/7万resize-contextを正常処理しprivate journal0とhistory上限を確認。byte全分割/invalid/metadata/resize/context/OwnerReplica/sync期限/queuePoisoned/cell64上限の6試験成功。finite既存integrationとlib回帰、Cell16/Arc/COW/Drop/unwind所有9試験成功。compiler/clippy成功。raw t1-*参照。

同cell無制限combiningの既存不具合はguardだけrevert→再build試験exit101→exact bytes/hash復元→再build試験exit0を確認。negative-combining.txt/t1-positive-combining.txt/combining-restoration.json。他build/reviewer/編集と重ねていない。
