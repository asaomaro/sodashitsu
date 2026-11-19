# Rust Linux PTY

`sodashitsu-pty`は`process` featureを明示したLinuxでだけ実PTYを起動します。LiveSessionとの実結合は--terminalのprobeで確認済み、製品serverの認証済みREST操作へ接続済みで、TUI/継続配信は親nativeの後続です。`capabilities()`はlinux_pty/pixel_resizeだけを公開します。process feature無し/非LinuxのspawnはUnsupportedです。未使用のFD/稼働process引継ぎ宣言は削除しました。

```sh
cargo test --locked -p sodashitsu-pty --all-features
./scripts/smoke --pty
```

## 起動と制御

IO・signal・timeを有効にしたTokio runtime内で`Pty::spawn(SpawnSpec, Limits)`を呼びます。runtime無しはNoRuntime、driver無しはTokioの前提違反でpanicし得ます（子を起こす前に登録します）。program/cwdは絶対path、args/envはOS文字列で、環境は指定mapだけです。TERMも呼出側が明示します。shell検索/解釈やcwd代替は行いません。

`Geometry`の行列は1..4096、pixelはu16（0は未指定）です。Linuxのkernel geometryとSIGWINCHを実子で確認しました。不正resizeはOSを変更せず拒否します。`geometry()`/`resize()`はprivate masterへ同期ioctlを行い、停止中/終了後はClosedです。stopと競合した受理済み操作は完了し得ます。

`read().await`はraw byte chunkを返します。UTF8変換/復号をせず、同じbyte列を利用者へ渡す境界です。PTYの通常line disciplineによるecho/CRLF変換等は子が設定する端末機能です（試験はraw modeで非UTF8/00を確認）。stdin/stdout/stderrは同じ端末で、別のstderr streamではありません。

`try_write(&[u8])`の成功はqueue受理で、配送保証ではありません。空inputはopenならno-op、停止後はClosed。TooLarge/Full/Closedを返した操作はqueue/counterを増やしません。callerはFullなら後で再試行し、未送信分を無制限に溜めない責務を持ちます。

内部処理は `try_write_tracked(bytes, deadline)` で同じ入力キューを使い、`PendingInput::wait` でカーネルが受け取った量を確認できます。`Written(n)` は全バイト、`Partial(n)` は途中まで、`Unwritten` は一度も書かなかったことを示します。結果の通知を受け取れなかった場合は `Unknown` です。書込み結果はアプリが入力を読んだことやエージェントが指示を処理したことを表しません。

期限には単調時刻を指定します。writerは期限を観測するとその入力を破棄し、書込み済みのバイト数を報告します。待ち行列で順番を待つ間は、通知が指定時刻より後になる場合があります。受取側が結果を待つのをやめても、自動的な再送は発生しません。

## 上限と逆圧

既定はchunk8192bytes、input/output各32件、TERM猶予200ms、shutdown deadline3秒です。chunk1..65536、各queue1..64、grace<=2秒、shutdown100ms..5秒かつgrace<shutdownを検証します。inputはqueue＋writer中1件、outputはqueue＋reader中1件を含め、各方向のpayload上限は`(chunks + 1) * chunk_bytes`です。Vec/driver/channelの管理領域やcallerが取り出して保持するbufferはこのpayloadとは別で、RSS上限の保証ではありません。

readerはoutput permitを取ってからだけreadし、queueが満杯ならPTY側へ逆圧が掛かります。`pause()`は新readを止め、すでにread/queue済みのchunkは利用できます。`resume()`で再開します。closing中はpauseを無視して残出力をdrainします。writeはpartial/EAGAIN/Interruptedを正しく再試行し、`pending_write_bytes/chunks()`はqueueと送信中の残分をO(1)で数えます（別々の同時刻snapshotではありません）。取消/破棄でもpacket guardが残量を解放します。

## 停止と終了の観測

`stop()`とhandleのDropはdata queueを通さず停止を要求します。`exit_observer()`で得たclone可能な観測者の`wait().await`からtyped ExitReportを受け取ります。callerはreadと終了観測を並行し、全PTYの停止/観測が完了してからruntimeを終了してください。runtimeを先に閉じる/abortする場合の完全回収は保証しません。

EOFはslaveの閉鎖です。stdin/out/errを先に閉じて生き続ける子を、EOFだけで終了扱いしません。supervisorはWNOWAITでleaderを未回収のまま所有し、TERM→猶予→最後のKILLをgroupへ送り、以後signalを禁止してからstd Child.try_wait/SIGCHLDで回収します。所有失効時はそのIDを再wait/killしません。callerはこのadapterの子を別のwaitpid(-1)等で回収しない前提です。

残出力は同じdeadlineまでdrainし、満杯のoutput queueをcallerが読まない場合はdeadlineで打ち切ります。`leader_reaped`/`io_drained`/`group_signal_error`/`timed_out`を確認し、不完全を成功と扱わないでください。所有を失った場合でもIOの期限超過はtimed_outへ反映します。leader未回収が残る場合は、既存SIGCHLD購読とstd Childを合図待ちの回収taskへ移します（追加group signal無し）。master/read/write FDはreport前に解放し、handleを履歴として保持してもFDを残しません。

通常の同group子孫は停止対象ですが、setsid等で逃げた子をOS sandboxとして止める保証はありません。`leader_reaped`は直接の子だけで、grandchildのzombie回収は新しい親の責務です。OS PIDは製品entity ID/UUIDではなく、public APIはraw FDを返しません。

## 検証と依存

Linux/WSL2で実TTY/controlling session/foreground group、argv/cwd/envの非UTF8保持、raw ff00、pixel/WINCH、不正resize、paused bulk262144bytesの逆圧と完全再開、非読取input飽和、通常/合図終了、TERM無視の通常group子孫停止、EOF後のleader寿命、FD継承/成功失敗反復の全FD数不変を検証します。開発fixtureのPythonは製品PTYの実行依存ではありません。

所有核と有界IO/終了は別コンテキストで点検し、Interrupted/所有失効時IO期限の回帰にfix-only負対照を付けています。unsafeはprivate OwnedFdのAsyncFd登録とasync-signal-safe pre_execへ閉じ、rootがexact registry sourceとhashを監査します。

root lockの既存rustix-openpty0.2.0/rustix1.1.6/nix0.31.3/Tokio1.54.1を使用し、Tokio netのsocket2 0.6.5だけを追加しました。既存版/checksumは変えていません。license/MSRVとprobe graphとの差は[依存監査](../.aidev/works/20261114-pty-linux-adoption/t1-dependencies.json)、受入証跡は[work](../.aidev/works/20261114-pty-linux-adoption/test-result.md)を参照してください。

これはLinux primitivesの採用で、PTYと保存状態の製品結線/正式性能/他OSの成立を代替しません。継続byte入力/資源制御と実PTY query/resize/同期期限/停止/FDは[端末コア](terminal-core.md)のLiveSessionで確認しています。
