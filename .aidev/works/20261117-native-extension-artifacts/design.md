# 仕様: native拡張の成果物HTTP配信

## 概要 / 設計方針
architectureで確定したcrates/artifactsにstrict現在契約とLinux FD／owned IOを置き、runtime::artifactsに実run／UUID bindingの現在認可、有界参照台帳とHTTP streamを置く。既存app／displayの権限とSourceを参照し、成果物だけの永続設定や別domain台帳は作らない。Nodeの通常拡張とRust拡張は同じNDJSON methodを使う。巨大HTMLをJSON化／全量copyせず、Linuxのpinned directoryとpreadで配信する。

## 対象範囲
crates/artifacts（DTO、file、有界IO）とserver runtime/artifacts（owner、broker、HTTPと試験）、appsのread-only認可snapshot helper、displayのcurrent script gate、ScreenPorts／server起動停止、http routing／assets CSP、Rust／Node SDKの現在artifact例／契約型、served browser結合、docsと恒久smoke。成果物用の保存schemaや旧readerは増やさない。

## 依拠する既存の事実
research F3〜F8／A1〜A7の一次sourceをrootが直読した。ScreenPortsのasync HandlerFuture、Authority→Source→Model guard順、現在bindingとproject、scriptEnabled、fixed assetとHost／Origin検査、Tokio開始済みblocking仕事がabort不能である点を前提とする。`apps/targets.rs:206` face_bindingは権限ではなく、artifact専用の現在instance照合helperを必要とする。`persist/file.rs:358`のprivate mode policyは一般成果物に使わない。Chromium spikeのGOはCSP実現性だけであり、native認可／IOの受入には数えない。

## インターフェース / データ構造
### NDJSON
- `artifact.open`必須object `{pane_id,instance_id,path,kind,stamp}`。未知field拒否。pane_id／instance_idはcanonical非nil完全UUID。pathはUTF-8最大4096byteの空でない相対path、最大64成分、各成分はliteral normal（空、.、..、NUL、backslash、root/prefix拒否）。kindはhtml／text／image。
- stampは必須object `{size,device,inode,modified_seconds,modified_nanos}`。size／device／inodeはcanonical unsigned decimal string（0以外先頭0無し、u64以内）。modified_secondsはcanonical signed i64 decimal string、modified_nanosは0..999999999の整数。JS NumberでFSのu64を丸めない。server内部はctimeも含む実metadataを保持する。最大file sizeは1GiB、全DTO16KiB／深さ4／node32。UTF-8／PNGのファイル全体検査は行わずkindをContent-Type宣言とする（不正内容はrendererの失敗として扱う）。
- success `{token,path,expires_in_ms:900000}`。tokenはCSPRNG32byte小文字hex64、pathは`/display-artifacts/<token>`。secret扱いでDebug／logしない。token衝突は既存entryを上書きせず再生成する。
- `artifact.close`はstrict `{token}`。現在実runのownerだけがcloseできる。存在しない／別ownerでも本文を漏らさず同じ `{}`、別ownerのentryは変えない。global script無効でもownerのclose／cleanupは可能（新規openとreadは不可）。
- featuresは実provider接続時のみopen／closeを広告。openはAllow::ScriptHtmlと現在global script gate必須。unavailableな非Linux backendはopenをunsupportedで拒否し、成功を広告しない。

### CurrentTarget
初回認可でactual RunContextからrun_id／admitted key／digest／workspace／tab／pane／instance／project absolute pathをcaptureする。文字列ownerを呼出側から受け取らない。instanceはpaneのcurrent main binding、または当該paneをanchorとするcurrent view bindingであり、実宣言とproject条件にavailableなものに限る。projectはworkspace.project_dirの明示値（cwdへの推測fallback無し）。
Registry Authority.with_pane_binding(Allow::ScriptHtml)→Source.with_current→Display Model→Artifact Stateの順。displayにread-only with_script_enabled closureを設け、実Model lock内でglobal gateを検査し、そのclosure内だけでartifactの発行／chunk commitを行う。Artifact Stateを保持したままRegistry／Source／Displayへ戻らない。設定変更と同じDisplay lockで直列化するため、禁止が先に確定した後に発行／chunk commitしない。監視loopはartifactから候補をcloneしlockを放して現在性を検査し、同generationだけを再取得して失効する。全guard中でIO／await／notificationを行わない。

### 台帳と上限
entryはtoken、CurrentTarget、Arc<File>／正確なmetadata、monotonic expiry、cancel generationを持つ。保存しない。予約を含めglobal128／実run8、同run open受付10件/秒。open IO同時4、全IO実行4、待機queue8、HTTP active stream4（HEADはIO中だけ占有）、stream/read待機も有限枠を先に予約する。無制限spawn／unbounded channel無し。cancel flagとexpiryはmonotonic、UTC wallclock変更で延長しない。

## 振る舞いの詳細
### open / file選択
1 strict parse／current target検査／finite quota reservationを同期実施。owned managerへjobが入る前の失敗は資源無し。
2 IO ownerがblock仕事を開始。明示projectをcanonicalizeしてdirectory FDを開き、identityを照合し、relative各成分をopenatのNOFOLLOW／DIRECTORY／NONBLOCK／CLOEXECで辿る。末尾はNOFOLLOW／NONBLOCK／CLOEXECで開き、fstatが通常file／size上限／stamp一致であることを確認する。事前pathだけのrealpath検査を認可にしない。root pathがopen前後に別identityへ変わった場合も拒否する。
3 IO終了後、同CurrentTargetのactual run／binding／project／script gateとdeadlineを再検査して予約をentryへ確定。caller返信が閉じた場合、または5秒admission deadline超過は発行せずFDをdropし予約を回収する。reply send失敗でもentryをrevokeする。結果不明の呼出側はopenを自動再送しない（ownerのclose／TTL／上限で残留を有限にする）。
4 request callerが取消でもmanagerが全blocking jobをjoinし、late completionを勝手に台帳へ復活させない。IO停止をtimeoutしたことを実OS仕事の完了とは呼ばない。

### HTTP GET / HEAD
Host／scheme／Origin／queryの既存検査を維持する。token所持によるreadなのでsession cookieやfake ConnectionGrantを要求しない。namespaceは厳密な小文字hex64一segmentのみ、query／encoded alias／追加segmentは拒否する。GET／HEADのみ（405 Allow: GET, HEAD）。不正／失効／別run等は404で情報を出さない。
台帳をcurrent認可しactive枠を取得、最初のowned fstatでmetadata一致を確認し、IO完了後にGET／HEAD共通でcurrent target／script gate／expiry／同entry generationを再検査してから200／Content-Length／型を確定する。stamp変化はentryをrevokeして409、後続は404。HEADは本文0、size0のGETも本文0。
GETは64KiB以下のchunkを一つずつpread(offset)で読む。offsetはstream固有で、File.try_cloneの共有seek offsetに依存しない。各read前後にFD metadata／cancel／current target／script gate／expiryを再検査し、失効時は未送信chunkを破棄してbody errorで打ち切る（200送信済み後は409へ書換えない）。期待長前のEOFもbody error。HTTP readerのbackpressureで先読みを増やさない。取消は次のchunkを発行せず、既に実行中のIOだけownerがjoinする。
HTTP streamは最大15秒の寿命、進行待ち5秒で取消。既存transportの接続全体20秒上限（transport.rs:113）がさらに先に切断する場合があり、長時間ダウンロード保証はしない。bodyがpollされなくてもtimer／managerが取消し台帳とFDを回収できる。stream objectはFDを永続保持せずtokenとgenerationだけを持ち、IO jobのみ必要なFD cloneを有限に所有する。無需要なbodyが残ってもshutdownでFDを残さない。

### 失効 / 停止
Source.changed／actual run stopped／global script gate変更／Clients statusとexpiryをowned監視loopで処理し、最大100ms毎に失効を掃除する。各open final／HTTP readでも現在性を同期再検査するため、監視tick待ちを許可の猶予にしない。失効時はentryのFDを台帳から外し、stream generation cancel、pending open予約を取消する。対象を再anchor／project変更／再作成しても古いCurrentTargetへ自動付替えしない。
shutdownは先に受付を閉じ、全参照／stream／予約を取消、queueをdrain／blocking jobを全joinしてからartifact ownerの終了を報告する。serverの既存lease所有drainに接続し、未完了IOをcompleteと報告しない。kernel／network filesystemで戻らないblocking syscallの絶対停止時間は保証せず、leaseを保持してincompleteとする既存停止方針へ従う。

### CSP / ヘッダー / 入力所有
artifactはContent-Type html=text/html UTF-8、text=text/plain UTF-8、image=image/png。全応答no-store／no-referrer／nosniff、Permissions-Policyは既存fixed frameと同じ禁止。X-Frame-Options／frame-ancestors selfはopaque親の表示を妨げるため付けない。bearer所持者が他の枠で表示できる限界をdocsに明記する。
artifact CSPはsandbox allow-scripts、default-src none、script-src unsafe-inline（eval／外部無し）、style-src unsafe-inline、img-src data: blob:、font-src data:、media-src data: blob:、frame-src none、object-src none、base-uri none、form-action none、connect-src none、worker-src none、webrtc 'block'。成果物から別artifact／本体APIへのfetch／子frame埋込を許可しない。別artifactのDOMはopaque originで読めない。ただし既知bearer URLへの同じ成果物frame自身のnavigationは親のpath許可内で可能であり、所持者が直接URLを読むのと同じ限界がある。これを「別tokenへのnavigation禁止」とは呼ばない。外部／本体APIへの自己navigationは上位script frameの限定frame-srcで拒否する。上位script frameだけframe-srcを現在許可Hostのscheme/origin＋`/display-artifacts/`へ限定拡張する。Host validation済みの値だけでCSPを組み、未知／注入文字列を反映しない。static frame、本体script-src／connect-src／sandboxは不変更。script frameの画像／fetchにartifact originを許可しない。
作者例はscript appに「成果物を開く」「成果物を閉じる」と名前付きiframeを表示する。選択済みpathを拡張process側でstatして正確なstampを送る。tokenは作者の現在表示にだけ使い、ログやHTML外のエラーへ出さない。遅い応答は固定instance／現display版を再検査して捨て、破棄frameを再作成しない。閉鎖はiframeを外してからowner closeする。focusは自動で内側へ移さず、Tabで内側へ入る／Shift+Tabで外側操作へ戻る標準経路を使う。内側opaque documentのEscapeを外側にbubbleする保証はせず、外側に戻ってから既存Escapeで退出する。悪意ある作者／成果物自身のfocus trapを同realm bridgeで防げるとは説明しない。

## エラー処理 / 異常系
NDJSONは固定code invalid_params／not_found／display_busy／unavailable／unsupported／internalと本文無しの汎用説明。path／token／OS error文字列を作者向けerrorやserver Debugへ丸出しにしない。実行済みopen結果不明と実未受付を区別し、自動再送無し。HTTPは404／405／409／429／503と固定error、body送信中はstream error。worker panic／lock poison／join不明ではclients faultし失効、成功を捏造しない。

## ドメイン固有の考慮 / 限界
UUID bindingを現在domainで照合し、旧JS stamp／初回readerは作らない。symlinkを全面拒否する現在policyは一般ファイルbrowseではなく選択成果物の制約。byte stampはimmutable snapshotではなく、同inodeの外部書換えをmetadataで検出し以後打ち切る（送信済みbyteは撤回できない）。OS sandbox／任意script CPU上限／他OS実機／正式性能は未保証。現在Linux backendと実SDK／servedブラウザを検証し、上位T7 task／desktop等へ継続する。

## 受け入れ基準との対応
- AC1: 実Rust／Node例のactual RunContext／ext.panes／domain bindingと明示projectからopen／close。runtime認可の拒否matrix、両SDK結合で検証。
- AC2: private FS fixtureのpath／symlink／open race／FIFO／old stampをactual descriptorに通し、quotaとFD回収を観測。
- AC3: actual Source／script設定／Controller停止／manual clock／Clients shutdownを入力に予約／entry／active stream失効とowned joinを検証。
- AC4: private real native HTTP clientのGET／HEAD／405／namespace／大きいfile／slow read／cancelを入力に64KiB streamingと正確なbody／headerを確認。
- AC5: injected有限queue／busy IO／manual expiry／changed FSを入力に上限・非破壊拒否・error redaction・late IO所有を確認。
- AC6: actual script app内iframeでheading／テキスト／画像をDOM観測し、parent DOMアクセス／fetch／API frame／別artifactのfetchと子frame埋込を実ブラウザで拒否、既存input matrixをscoped再検証。
- AC7: 実Rust／Node SDK／Authority／HTTP／配信Vue、実build負対照／exact復元、committed外部smoke、cross／fresh finalをtest-resultに記録。
- AC-I1: 作者例のnamed操作から実成果物を開閉、revoked URL再読は404、errorは可視テキスト。
- AC-I2: actual late open／binding変更／display版変更を入力に自動再送／late frame復活無し。
- AC-I3: served例でTab／Enter／Space／Shift+Tab→外側Escape、実PTY bytes不変を観測。
- AC-I4: actual DOM focusとlate応答／closeを入力に新しい利用者focusを維持、disposed frameへの復帰無し。
- AC-I5: 実browserのkey／wheel／pasteと既存app／terminal／view購読を観測し既存所有の維持を確認。

## T3一次検証で確定したブラウザの限界
Chromium153.0.8010.12でquoted `webrtc 'block'` とconnect-src noneのopaque frameを実行しても、task専用loopback STUN listenerへ4 UDP要求が到達した。directive無しcontrolも4。外部HTTP／frame／workerのCSP制限と、WebRTCまで含む全ネットワーク遮断は別であり、後者を保証しない。固定参照docs/display.md「止まらなかった」「残る限界」も信頼したscript-htmlだけを許可する既存境界を明示する。Nodeのquirkを合格条件へ移さず、現ブラウザの実測を現在の制約として残す。AC6は通常のHTTP／WebSocket／frameとDOMの隔離を判定し、WebRTCは未遮断としてdocs／設定説明へ引き継ぐ。
