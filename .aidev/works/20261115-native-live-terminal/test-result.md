# 検証記録: 継続端末

## T1
継続long testはreleaseで64MiB超/100万feed超/7万resize-contextを正常処理しprivate journal0とhistory上限を確認。byte全分割/invalid/metadata/resize/context/OwnerReplica/sync期限/queuePoisoned/cell64上限の6試験成功。finite既存integrationとlib回帰、Cell16/Arc/COW/Drop/unwind所有9試験成功。compiler/clippy成功。raw t1-*参照。

同cell無制限combiningの既存不具合はguardだけrevert→再build試験exit101→exact bytes/hash復元→再build試験exit0を確認。negative-combining.txt/t1-positive-combining.txt/combining-restoration.json。他build/reviewer/編集と重ねていない。

## T2
未使用fd_adoption/live_handoffのcurrent宣言/全producerを削除。unsupported feature-mode4試験成功。残りnative parser/metadata10試験も成功、terminal合計42 unique/Cell所有9/PTY unsupported4 = 55 unique。releaseの新規PTY4回（正常3/paused停止1）でquery3種/Unicode・invalid回復/resize/266240byte bulkのpause-resume/idle同期期限/exit23/FD不変を確認。全consumer check/clippy/fmtとrelease --terminal成功。--terminal入口内にlive probeを接続したためsmokeconfigは15入口のまま、新表面を未起動にしていない。正式性能や製品server結線を完了扱いしない。
