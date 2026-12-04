# Root一次照合

固定TS HEAD176b20258b2082fa92b70abebc07e08e3023caef、変更しない。`docs/tui-parity.md:159` W31は任意ファイルのリンク/ドロップを外側端末へ委ね、ブラウザーだけがサーバー越しの転送を扱う。`同:97` H44と`packages/tui/src/image/ImagePaster.ts`は画像clipboardと画像用begin/chunk/commitの実装で、任意ファイルの転送UIではない。rootがTuiApp/全tui/srcのupload/file転送導線を検索して照合した。TSに同じ任意ファイルの端末内転送があるとは断定しない。

Rustの固定台帳T9.03.file-transferはremaining、Web転送は`.aidev/works/20261128-native-web-file-transfer/`でlocal/SSH受入済み。`crates/protocol/src/dropped_file.rs`の256MiB/名前/保存pathとremote型、`crates/server/src/runtime/http/dropped_file.rs`のPOST/実接続grant/run検査が現在の入口。`crates/tui/src/connection/clipboard.rs`はHTTP画像全量POSTと有界replyであり、大きな任意ファイルへ全量Vecをコピーする案は使わない。`crates/tui/src/input.rs:713`以降のprefix一覧にfはなく、グラフa/fork Fと衝突しない。既存TUIは任意ファイルclient/画面を持たず、clipboard/機器選択/共通入力の実装をresearchで照合して再利用する。

現行一次照合の追加はresearchへ追記する。稼働state・元repo・実アカウントを操作しない。


Root追加直読: `machines/control.rs:127` の実capabilityはDROPPED_FILE_UPLOAD_CAPABILITY=`dropped-file-upload-v1`。`machines/proxy/websocket.rs::websocket_input_bytes`は広告がある場合だけfile chunk360KiBを受理する。`ws/dropped_file.rs::Screen::accept`はTerminalClient actor必須で、通常local WSへ流用できない。`dropped_files/ingress.rs::admit_remote`は現在actor/session/connection、workspace/pane/runをbindし`conversation_scope(bound,Some(actor))`でscope取得。`panes/work_binding.rs::publish_run`はconnection.publish_with_attachmentとrun lockを実効果時に保持する。

現行Vue `web/src/client.ts::droppedFileOwner/inputDroppedFile`は現在connection/epoch/activepane/painted/run/bindingを捕捉し、一転送と共通最大32入力を保持する。`remoteFile`は同じsocketの専用単調ID、最大4in-flight、112chunks/s、beginACK前もknownUUIDcancel、commit欠落はunknownとし、`dropped-file.ts::droppedFilePaste`は単引用内部escapeと末尾空白、現在modeの8192byte以内で一度貼る。任意ファイル用の既存sourceとしてこれを直接参照する。


## T1初稿のroot一次点検（未実行）

作者STOP後にsourceを直読し、初回compile前に同じT1へ修正を依頼した。`connection/dropped_file.rs::local_upload`のcredit/data閉鎖が宣言長前のclean EOFになり得ること、HTTPの認証/run失効が保存後の応答拒否かもしれないのに常に確定失敗へ落ちること、`FileLane::reply`が通常入力用response decoderでfile固有codeを失い不正commit receiptで接続全体を落とすこと、`FileSourceHost::start`が子作成後にrequest失敗するとIDを返さずlive slotを残し得ることを確認した。関連する実装と目的に即した試験を作者へ依頼した。

初稿のsync read_frame short-read試験は親poll_replyのasync取消安全性の証明ではなく、内部FileLane試験はTabConnection::receiveの実socket混在の証明ではない。既存test_connectionを使う実WS/入力reply混在と、親の部分pipe read再pollの追加を同じT1へ依頼した。これはrootの事前点検であり、独立taskcheck件数や実行失敗・負対照の証跡へ加算しない。まだfmt/build/testsは一切実行していない。


## T2のguard経路の起点を固定する

rootは`Interactive::accept`がwaitingを取り出した後、request.acceptが失敗するとfinish_inputを通らないことを直読確認した。file貼付の確定拒否は予約を明示解放し、結果不明や認証/実行失効は旧保留ごと無効化する。Solの実装ガイドも同じ注意をT2作者へ渡した。

描画guardはSignals.handle_outer経由でキーを扱い、Viewerの通常read経路だけではFileToggleを取りこぼす。T2作者へのroot回答は、Signalsに後で現在対象を取り直すboolだけを置かず、Viewerが最後に公開した有効な選択/接続/realm/route/workspace/tab/pane/runの起点stampを同時に保持し、最初のViewer loopで同一性を再照合するものとした。同じrun/routeでのframe/buffer/mode更新は許し、貼付直前は最新paint/ACKを要求する。対象交代後の新しいrunへ古いキーを当て直さない。起点がまだない未描画中のキーは将来の対象へ補完しない。


T2初回sourceをrootが直読し、独立2件と別に以下を修正対象へ渡す。`Viewer::heading`の新cueは重要なremote優先noticeより先へ付けない（既存実assert失敗）。`Interactive::begin_switch`がfile_openingを解除しないため、接続交代時にSignals.file_toggleだけ消えると新画面でもread/read_batchが全キーを破棄し続け得る。`file_transfer`にfile_availableの呼出がないため、取消後の退役IDが残る時に新たなConfirmでfile_sendのTransportへ落ち、正常端末まで失効させ得る。新転送の確定だけを理由付きで拒み、結果詳細は読めるままとする。sourceは実行後固定照合済み、作者を再開する前に失敗生出力を保存した。

## T3実経路の段階確認

rootが通常配布pairの実PTYからReturning停止・fileACK後の結果heading未更新を検出し、T2修正に戻した。双方について修正だけを外した実assert失敗とbytes/mode復元後の保存済み同一fixed test binary成功を確認。修正pair18120251では通常両入口・登録実OpenSSHの基本送信が成功した。原典/TSへの追加互換処理は導入していない。上流Solの受入照合を参考に、残りは容量/操作境界、保存応答hold/loss/取消/期限、入力ACKloss/所有交代、非対応cap/既存回帰の利用単位で同T3内にまとめ、全組合せや新subworkを増やさない。rootが実際のAPI/fixture/証拠を直読して最終受入を判断する。

## debug R1の外部primary照合（主担当が実施）

実インストールclientはOpenSSH_9.6p1 Ubuntu-3ubuntu13.20。対応するupstream tag V_9_6_P1の原文を主担当が直読した。session.c:365のdo_exec_no_ptyは485–487でssh_packet_set_interactiveを呼び、packet.c:2019–2033はinteractive値にかかわらずset_nodelay、misc.c:158–176はTCP_NODELAYを1にする。実Ubuntu binaryの全patch集合や実sshd対向までは追加検証しておらず、ここはupstream sourceと今回の対向fixtureの比較とする。

- [OpenSSH packet.c](https://raw.githubusercontent.com/openssh/openssh-portable/V_9_6_P1/packet.c)
- [OpenSSH noPTY session.c](https://raw.githubusercontent.com/openssh/openssh-portable/V_9_6_P1/session.c)
- [OpenSSH TCP_NODELAY misc.c](https://raw.githubusercontent.com/openssh/openssh-portable/V_9_6_P1/misc.c)

local cached Paramiko transport.pyにはTCP_NODELAYの設定がなく、PJ fixture smoke_machine_ssh.pyの既定も未設定、既存SODA_TEST_TCP_NODELAY=1で対向socketへ設定できる。rootのcounterfactualではこの一項だけと、重いobserverの有無を別々に比較した。observerはnative_ws.pyで全mask payloadをPythonでunmask/JSON化するため時間測定の正式経路に載せない。Nagle/遅延ACK個々の因果時刻を全て測定した主張はしない。

- Debug D1 retry: fresh implementation stopped before root execution; additional unplanned lookup 1 (`soda.rs` exit-code classification), aggregate 9. Shared display report uses Arc/Mutex without await under lock. Readiness after reconnect uses existing kernel pending-byte quarantine; delayed arrival after the new readiness boundary cannot be attributed to an old operation. Actual unconsumed outer-TTY bytes across restoration remain part of T3 verification. No taskcheck R3; all post-T2-check repairs carry to cross and fresh final.

- Root primary verification for zombie observation (runtime `6.6.87.2-microsoft-standard-WSL2`): [matching release exit.c](https://raw.githubusercontent.com/microsoft/WSL2-Linux-Kernel/linux-msft-wsl-6.6.87.2/kernel/exit.c) `do_exit` lines816/840 invokes descriptor teardown before exit notification; `exit_notify` line696 publishes the zombie. [matching release file.c](https://raw.githubusercontent.com/microsoft/WSL2-Linux-Kernel/linux-msft-wsl-6.6.87.2/fs/file.c) lines365-415 clears/closes the file table. The private internal source is a single-thread separate process without shared files; observed same-starttime Z therefore establishes the source descriptors are no longer owned by it. Zombie is not reaped: the test still requires same-child disappearance after normal viewer exit. [proc_pid_fd documentation](https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html) describes ptrace-based access checks; the exact reason this namespace rejects zombie fd enumeration is not separately traced. Do not equate arbitrary PermissionError with successful cleanup.

- Two-pane witness repair: cfg(test) additional target subscription helper is a necessary fixture follow-up in connection/tab.rs, fresh retry author reports one extra code-anchor lookup. Aggregate unplanned code lookups now10 (T1four/T2three/T3initialstorageone/freshreportexitone/freshmultitargetone). Required convention rereads are not code-anchor exploration. No T2 taskcheck R3; cross and fresh final must include arbitrary-pane ACK publication, queued owner retry, no extra redraw loop, normal input and selection/readiness boundaries.

- T3 follow-up author reports one code-anchor lookup for the exact existing pane stop/start HTTP operation. Aggregate code lookups now11 (previous10 + this1); no added count for required convention reading. Native source-cancel verification must establish a real queued recheck request to the SIGSTOP child, not just a Preparing label. Root read [Linux pipe(7)](https://man7.org/linux/man-pages/man7/pipe.7.html), FIONREAD counts queued unread pipe bytes without consuming them. Private probe must be closed before cancellation and must never read the pipe; zero-before-y then positive-after-y plus same child T-state proves the intended stalled read boundary. This is Linux-only verification and changes no product or pipe capacity.
- Additional root static finding within the D16 fix: a fake PasteAck without a real outstanding pane_input cannot prove late-reply safety. The test now sends real bytes and leaves the ACK pending before owner change. That path must seal the file report and discard the old physical socket before restoring new input, preserving sent-prefix-only input unknown and no old ID carried to the new socket. The full real restore and old-reply release remain T3 actual-PTY checks.
