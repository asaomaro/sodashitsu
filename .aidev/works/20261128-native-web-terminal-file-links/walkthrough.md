# 端末ファイル操作のレビューガイド

端末出力の参照から、対象OSで開くかブラウザーへ取得し、ドロップ時は照合できた元パスを使えるようにした。通常端末とエージェント専用窓で同じ操作を使う。SSH先の同名ファイルを手元の内容へ読み替えず、古いrun・WS・物理接続・描画へ効果を適用しない。

## 確認する境界

- `terminal_files/{lookup,mod,opener,download}.rs`: OSのcwd/home・可読範囲、用途と短命の準備ID、受付と取消、実体の差替え、保持FD。openerは受付後の子を独立回収する。
- `transport/terminal_file.rs` と `bridge/dispatch.rs`、`machines/terminal_file_download.rs`: 本文生成と最終flushの区別、BとAそれぞれの送出、対象と所有WSが合う取消、物理fenceと実収束。通常チャネルの検査を維持し、専用downloadの重複gate再入を避ける。
- `terminal-file-*.ts`、`Client::terminalFiles/prepareFile`、`TerminalPane.vue`: nativeセル/OSC8からの候補、古いprovider callback抑止、owned modalと元bind取消、native anchor一回、同じ入力FIFO・引用上限。元パス照合後の上限エラーでコピーへ進まない。
- T5の共通HTTP是正は非Focus/nilのwaiting_notice_idを通知照会前に拒否するだけ。通知unitは現行occurred_atの実値をlive通知と照合する。D23/D24と負対照・修正後の根拠を確認する。

## 検証の読み方

`test-result.md` は初回の失敗、負対照、復元、C2と最終C3のSHA・成功範囲を分けている。最終レビューの数字パス・ディレクトリ権限の二点をD26で修正し、C3の異なる成功caseは2408件。全てを一回のコマンドでgreenにしたという意味ではない。serverの15 ignoredやOS・実syscall同時停止・正式性能測定などの未検証は隠さない。C3でlocal8・SSH6・20秒保持1、TLS/OpenSSHプロセスと保存実体を確認した。固定a0548e45の別worktreeによる起動smoke（local2/SSH1）も成功した。別contextの最終再reviewを経てlocal deliverする。全移行が終わるまでpush/PRを行わない。
