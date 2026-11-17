# runtime検証記録（coding中）

## T2: prepared resources / owned activation
root primary server lib206 unique passed/0failed（既存201＋新5）。関連owner8は206に含み重複加算しない。all-targets clippy -D warnings、global fmt成功。raw t2/primary.log/clippy.log。

private PATH/HOME相当の明示fixture executable/隔離StateFilesだけでactual nativePTYを起動。Checked snapshotのliteral argv、program/args/cwdがopaque InitialLaunchから上書きされること、root置換後の同じcwd inode、exec後directory FD非残留、TTY/exit/reap/IOdrainを確認。別のbarrierはactual blocking closureに入ってからcallerを取消し、directory/StateFilesがactual settlementまで保持されることを観測する。prepare単独ではchild無し、spawn permitと取消した資源待ち手、actual spawn失敗の回収も確認。

負対照3はprepareのspawn枠、checked literal argv、directoryのactual spawn lifetime。各raw logとnegative.jsonにnamed FAILED/exit/SHA/byte完全復元を記録。変異中に別edit/build/review無し。current fullserver lib206は全変異終了後のexact sourceから実行し、旧201を理由なく別途再実行していない。

実extension Authority/Hub保存/current activation commit/feature告知/両SDK/UIはまだ未結合。初回の新test compile時に存在しないResult helperを使った箇所を通常のmap/unwrap_orへ修正してから実行し、compile失敗を機能検証件数に含めない。他OS/正式資源改善は未受入。
