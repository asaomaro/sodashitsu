# 調査: 端末のファイルを開き、取得し、元の場所を使う

## 調査の問い

- Q1: 固定TSでのパス候補、URI、同一マシン、元パス利用、open/downloadの判断と、そのまま引き継がない制約は何か。
- Q2: 現在のRustのセル/折り返し/OSC8、現在cwd、物理接続・run認可をどこから取得するか。
- Q3: 有界FD読み取り・HTTP配信とSSH中継を再利用できるか。全量保持・期限・ヘッダー/ブラウザーの制約は何か。
- Q4: 修飾クリック、キーボード選択、設定、確定/取消/フォーカスの規範と既存部品は何か。

## 判明した事実（変更前のスナップショット）

固定TSは `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。Rustは先行8a4f29d2/b00436d6と同じproduct source。外部原典と下記既存ソースはrootが直接読んだ。Solの内部探索メモは起点として使い、採用した各契約は原文で再確認した。

- F1 (Q1): TS `packages/web/src/term/fileLinks.ts::findPathCandidates/createFileLinkProvider` はURL内部を除くパス候補、行/列suffix、a/・b/を外す代替、8行までの折り返し、UTF16位置→セル幅の対応、asked連番で古い非同期結果を拒否する。`docs/file-links.md` は相対名をその時点のpane cwdから解くと明記し、表示行の生成時cwdの追跡は約束しない。空白入りplain pathは拾えずOSC8なら扱う。
- F2 (Q1): TS `FileTransfer.ts::isLocal/openNow` と `auth/LocalLogin.ts:61,79` はbrowser設定auto/local/remote、物理remote/local IPの正規化・同一IPまたは双方loopback、SSHの強制remoteを使う。port-forward/container/proxyで自動が誤る限界をdocsに記載。未証明の一般Webを一律download専用にする契約ではない。
- F3 (Q1): TS `FileTransfer.ts::localPaths` はURI全件を解決し、Fileもあれば件数・順序・file種別とsizeを照合する。Fileがなければ確認済みdirも元パスに使える。不一致でFile内容があればcopy、URIしかなければ未確認pathを貼らず理由表示する。`protocol/src/file.ts::fileUriToPath` は空host/localhost/対象hostname以外とUNCを拒否、percent decode後の貼付可否を確認する。
- F4 (Q1): TS `file/FileOpener.ts` はLinux desktopのxdg-open、WSLのwslview等をshellなしargs[path]で起動し、辿った先の実行になる種類を拒否する。unavailableのみ普通fileのdownloadへ移る。2秒を過ぎた子を成功扱いしunrefする契約は、現在Rustのaccepted effect所有へそのまま移さない。dirはlocalで開けるがdownloadしない。
- F5 (Q1): TS `file/FileAccess.ts::read` はstat regular→open→fstat regular、256MiBとoffsetを確認してchunkを返す。同 `FileTransfer.ts::download` はsize/mtime/各chunk/前進を確かめるがparts全体をBlobに保持する。この全量保持はRust新要件の実装起点ではなく、有界FD/streamへ置換する。statとopenの間の差替えはRustの既存NONBLOCK/FD確認を使って扱う。
- F6 (Q2): Rust `web/src/protocol.ts:19,247` のRow/cellsは文字列とUTF8長・native幅・columnを持ち、stylesにhyperlink、wrappedは次行へのsoft wrap。`web/src/terminal.ts:32,60,97,152` はsafeLinkでHTTP(S)だけをpaintし、NativeDisplay.previous/order/row keyで描画・選択文字を扱う。`TerminalPane.vue:110` もHTTP(S)の修飾クリックだけ。rawVTを再parseする必要はない。
- F7 (Q2): `crates/terminal/src/metadata.rs::CwdHint` はfile URIのサイズ・escape/UTF8/control/userinfo/port/query/fragmentを検証する表示ヒントで、FS認可ではない。local_pathはurl::Urlのローカル変換なので任意の対象hostname受理とは同じでない。file link用host照合は別に必要。
- F8 (Q2): `crates/pty/src/linux/observation.rs:153,170` は所有PTYのforeground group leaderのcwdを読み、その前後にプロセスとforegroundを再検証する。FD/履歴行のcwdは返さない。`panes/graph_worktrees.rs:50` はforeground→OSC7→configuredの順と、選んだsource/cwdの再確認を持つがグラフ固有契約。リンクにfallbackや履歴時cwdの証明を無条件に要求する根拠ではない。
- F9 (Q2): `panes/work_binding.rs:75` のpublish_runはtarget、ConnectionGrant/bridge actor、runを囲む。`panes/owner.rs:559,572,581` のBindingRunは停止/完了/closedを拒否し、稼働runの所有である。先行 `dropped_files/ingress.rs:375` は通常端末でもContext.bind→conversation_scope→publish_runを使い、agentであることの検出や永続work-bindingの設定を必須にしていない。
- F10 (Q2): `transport.rs:134,171` は物理TCPのpeer/localをTLS前にAcceptedPeerとして保存しExtensionへ渡す。`http/preview_origin.rs:18,26,34` はprivateな両アドレスとTLS bitを持つが、qualifiesはpreviewのloopback/Host/Origin/Forwarded検査で、file localityそのものではない。bridgeのmux HTTPはAcceptedPeerなし。
- F11 (Q3): `persist/src/file.rs:180,350,364,419` のBoundedFileはNOFOLLOW/NONBLOCK/CLOEXEC、FD種別/size/policyとread_window_stableを持つがContext lifetimeに縛られ、worker外へFDを返せない。ReadPolicy::privateはUID/modeを制限するので、通常OS可読範囲にそのまま使わない。
- F12 (Q3): `artifacts/src/file.rs:103,135,227,270` のSelectedFileは保持FD・親/名前のidentity・ctime/links等を検査してread_atする。`artifacts/src/io.rs:132,178` のIoOwnerはstarted jobの取消/実収束を所有しArc<SelectedFile>を返す。現chunk64KiB、IO active4/queue8/5秒、file1GiB。`types.rs:61` のRelativePathはcolon/backslash等を拒否し、一般Linux絶対名の既製resolverではない。再利用には用途に合う入力型が要る。
- F13 (Q3): `server/runtime/artifacts/body.rs::Head/Lease` はBody::from_stream、chunk前後の所有/期限、Dropによるslot解放の例。ただし同Brokerのtargetは `artifacts/targets.rs` の拡張authority/ScriptHtml/instanceに結び付く。HTTP artifactsは文書表示用bearerとCSPであり、通常cookie認証のattachmentの権限として流用しない。
- F14 (Q3): `machines/proxy.rs:525-575::request_once` はhyper responseをBODY_LIMIT=4MiB+8192まで全量to_bytesしてからReplyにする。`web/src/client.ts:339::http` も文字列を上限まで集めてparseする。ここを256MiBのdownloadにそのまま使えない。
- F15 (Q3): `http/machines/relay.rs:36,55,75` と `bridge/dispatch.rs:36,100` はASCII512-byteの固定path allowlist、query/percent/二重slash等の拒否、限定headerを持つ。普通relay HTTPはSoda-Machine-Connection-Id header必須だがbrowser anchor/downloadはcustomheaderを付けられない。WSだけ物理connection IDをURLへ置く既存入口がある（同relay.rs:90）。downloadのURL/権限搬送とstream上限は新たに明示する必要がある。
- F16 (Q3): `transport.rs:24,31` はHTTP接続20秒、admitted uploadだけHttpDeadlineで延長する。`http.rs:241,263` は本文既定8KiB/5秒、handler10秒。通常response bodyのslow readerも接続寿命に含むため、downloadのstream期限を選ぶだけでは不十分。
- F17 (Q4): `TerminalPane.vue:19-70` のoperation/focus revision/owner捕捉、`WorkspaceSession.vue:930-954` のbrowser別localStorage設定（失敗時ページ内適用、storageによる別tab反映）、`machine-scope.ts::MachineTransport` のbinding/physical connection rotationが既存の結線起点。現在Environmentはfetch/socket/binding/sleepだけで、download用URL生成の契約はない（client.ts:73）。

## UI・外部仕様の原典

- F18 (Q1/Q3): [RFC8089 §§2-5](https://www.rfc-editor.org/rfc/rfc8089) はfile URIのabsolute pathとlocal authorityの意味を規定する。無authority/localhostと非local hostを区別すること、文字列を権限にしないことを根拠にする。更新[RFC9844 §3](https://www.rfc-editor.org/rfc/rfc9844)はRFC6874参照の削除であり、未知hostをそのままlocal pathとみなす根拠にはしない。
- F19 (Q3): [RFC6266 §§4.2-4.3](https://www.rfc-editor.org/rfc/rfc6266) のattachmentとfilename*、[HTML §4.6.6](https://html.spec.whatwg.org/multipage/links.html#downloading-resources) のdownload hyperlink/HTTP filename処理を直接確認。ブラウザー標準のdownloadとHTTP response streamを接続する設計材料であり、JSでBlob全量を持つことは要請されない。
- F20 (Q4): [APG Dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) は開始時に内側へfocus、Tab循環、Escape終了、終わると妥当な起点へ復帰。[APG Listbox](https://www.w3.org/WAI/ARIA/apg/patterns/listbox/) は選択と実行を区別し、矢印/Home等で選択。option内にbutton/linkを混ぜない。native select/listと別の確定buttonが利用可能なパターンで、項目focusだけで外部起動しない。これらと現行TerminalPane/設定の扱いを併せ、キーボードでも同じ操作を提供する。
- F21 (Q3): [xdg-open公式manual](https://portland.freedesktop.org/doc/xdg-open.html) はdesktop session内で既定アプリへfile/URLを渡すコマンドと終了コードを示す。端末の文字列をshell commandとして渡す用途ではない。実行拒否・受付/完了/不明とプロセス所有は現Rust規約に合わせてdesignする。

## 影響範囲 / 実装アンカー

- A1 (F1/F6): `web/src/terminal.ts::NativeDisplay` / `protocol.ts::cells/Row`、`components/TerminalPane.vue::linkHandler/apply`。固定TS fileLinks.tsの純粋候補抽出と範囲対応を参照し、native cells/metadataへ接続する。
- A2 (F2/F10): `runtime/transport.rs::accepted/connection`、`http/preview_origin.rs::AcceptedPeer`。実アドレスの取得点で、preview認可をfile localityへ流用しない。
- A3 (F3/F17): `web/src/dropped-file.ts` / `client.ts::inputDroppedFile/prepareFile/pump`。既存の単一FIFO、20秒/取消、8192-byte貼付、引用・順序を使い、専用保存path validatorを汎用元pathへ流用しない。
- A4 (F7/F8/F9): `runtime/panes/{owner,work_binding,graph_worktrees}.rs` / `pty/linux/observation.rs::working_directory`。現在cwdの捕捉とowner/run認可の起点。一般file resolveは未実装。
- A5 (F11/F12): `persist/file.rs::BoundedFile`、`artifacts/{file,io,types,limits}.rs`。有界IO/同一FDの再利用候補で、通常path向け型と権限の分離が必要。
- A6 (F13/F16): `runtime/artifacts/body.rs` と `runtime/transport.rs::HttpDeadline`、`runtime/http.rs::bounded_body`。pollごとの再認可、実資源のDrop/settlement、stream寿命の例。
- A7 (F14/F15): `runtime/{machines/proxy,http/machines/relay,bridge/dispatch}.rs`、`web/src/machine-scope.ts`、`machines/control.rs::CAPABILITIES`。専用の有界streamとURL/relay認可の接続点で、generic to_bytesの上限を全体で緩めない。
- A8 (F4/F9): `panes/operator_jobs.rs` / `owner.rs::activate_owned` は受付済みprocessの所有例（通常file opener自体は未実装）。Linux openerの選択・実行拒否と新しいサーバー受け口は新規。
- A9 (F17/F20): `WorkspaceSession.vue` の現在browser設定とmodal/inputBlocked、`TerminalPane.vue` のUIキー/owner/focus。AgentTerminalWindow/PaneViewへの結線も同じworkに含む。

## 実現性 / リスクと実装時の注意

- 実現可能なFD/stream/owner部品はある。既存成果物の権限、private UID policy、RelativePathの制限、全量HTTP応答をそのまま採用して「再利用済み」にしない。無関係な汎用capability/互換フレームワークを新設しない。
- rawVTやxterm内部状態を再解釈せず、現在の検証済みnative snapshot/row/cellsを用いる。plain候補と明示OSC8の優先、古い解決結果を現在の別rowへ描かない条件を仕様化する。
- リンクの現在cwdは表示時cwdではない。既存グラフのfallbackを無条件な証明にしない一方、新しい履歴cwd追跡基盤も作らない。
- 通常認証・OS可読範囲で、実在regular file/dir以外（FIFO/device等）を止まるopenへ渡さない。name→FD差替えを検証し、元パスを貼る場合も現在の所有を確かめる。
- 型/JSON/ファイル/ヘッダー/件数/queue/期限/FD/同時streamを有界にする。capture metadataとactual effectの認可を分け、caller消滅でaccepted仕事やcleanupを失わない。
- 元repo/固定TS/稼働server・PTY・実state不変更。fixtureだけ、既存release targetを再利用しdebug/別全量targetを作らない。GUIは所有する隔離windowだけ。

## designへの申し送り / 残る確認

1. local/SSHのmetadata/control、browser標準downloadのURLと物理所有搬送、A/Bの限定stream経路を確定する。旧generic relayの4MiB上限を全体で拡張しない。
2. 通常path用の有界FS/保持FDを既存部品へ最小に適用する方法、サイズ/件数/FD/IO/TTL/stream期限、server shutdownへの実収束を確定する。
3. 稼働runの対象確認とcwd fallback、停止/交代後の結果、OS openerの受付/子所有/結果不明と明示取消の順序を確定する。
4. キーボード用の候補選択、modifier click、download gesture、locality設定、対象失効でのfocus/表示を簡潔に決める。実Chromiumでdownloadと取得バイト/中断を検証する。

この調査は静的読取と原典照合。現在のfile download/openerの実機動作、実HTTP大容量stream、異なるOS/OSアカウントの受入はまだ行っていない。


## design中の追加確認

- F22 (Q3/Q4): rootの隔離HTTP/Chromium153.0.8010.12 probeで、利用者のbutton clickから6秒待った後のsame-origin `a[download]` activationがCookie付きGETとなり、attachment/filename*=UTF8の16MiBを64KiB streamとして保存できた。日本語/引用符を含む.html名と全SHA-256一致、元ページURL不変を確認。JS fetch/Blob保持は使わない。`node .git/aidev-notification-fixtures/file-download-browser-probe.mjs`、exit0、raw `file-download-browser-probe.log`（6116ms）。これはAPI実現性の確認であり、製品の認証/SSH relay/大容量/取消の受入ではない。他ブラウザー/全ポリシー条件は未検証。

- F23 (Q3): rootがlock済みHyper 1.12.0のregistry source `src/proto/h1/dispatch.rs::poll_write/poll_inner`、`io.rs::poll_flush/poll_shutdown`、`conn.rs::poll_shutdown` を直接読取。既知Content-Lengthやis_end_streamでBodyを破棄する経路があり、poll_frame(None)の観測を必須とする設計は不可。内部writebufのflush後にinner.poll_shutdownを呼ぶため、close限定の輸送wrapperで全データ生成の印と最終flushを確認できる。connectionのOkだけは処理済みread error経路もあり、sent判定には不十分。製品側 `runtime/bridge/stream.rs::MuxStream::poll_flush` はoutgoing_empty、poll_shutdownはfinish_send後outgoing_eofを待つ。空本文を含むtransport完了の構造設計と実試験へ引き継ぐ。

- F24 (Q3): rootがLinux man-pagesの[open(2) O_PATH](https://man7.org/linux/man-pages/man2/open.2.html)と[proc_pid_fd(5)](https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html)を直接確認。O_PATHは本文を開かずfstatでき、親に検索権を要するが一覧の読取権は要しない。procのFD経由で新しい読取FDを開く場合にも対象の読取権を検査する。uid1000の隔離probeで、元名の差替え後も保持した通常FDと読取FDのinode一致/元内容、FIFOのmetadataのみ取得、mode0100の親をO_PATHで辿って子を読む条件を確認（fixture `terminal-file-opath-d2cc3f64-03b3-4b17-aa0c-4f5f815d6aa3`）。製品のread前後/取消/同一実体確認はT1で別途検証する。proc利用不可は失敗とし、名前を再openするfallbackを作らない。
