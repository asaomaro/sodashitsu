# Nativeサーバーの起動とCLI

Linuxで、新規状態のRustサーバーを起動できます。現在は認証、ワークスペース作成/保存、実PTYの起動・入出力・resize・停止、HTTPによる表示文字列の読取り、通常停止・再起動を提供します。継続WSのsemantic描画snapshot/差分と再接続も提供します。Vue/TUIの画面接続、デスクトップは後続です。HTTPS/WSSは明示証明書で提供します。保存されたpaneはnot_runningとして読み戻し、明示startで同じUUIDの新規processを起こします。

## 起動

```sh
cargo build --release --locked --bins -p sodashitsu-server -p sodactl
./target/release/soda serve --state-dir "$HOME/.local/state/sodashitsu-rust" --listen 127.0.0.1:0
```

state-dirは絶対パスで明示します。新規missing状態だけを初期化し、既存の不正形式・未知版・不正な権限は修復せず拒否します。`--listen`省略時も`127.0.0.1:0`です。port 0はOSが空きportを選び、stdoutの`{"event":"ready","api_version":1,"url":"http://127.0.0.1:実port"}`で知らせます。成功ready以前には接続先を表示しません。

最初に資格情報を作成したときだけ、stderrの`token_created`にログイン用tokenを表示します。通常の再起動で再表示・再生成しません。token/sessionは32byteのcanonical base64url（43文字）、ディスクにはSHA-256 verifierだけを保存します。この明示出力を共有ログに保存しないでください。

引数なしの`soda`は現時点ではusage/終了コード2です。TUIはまだ接続していません。`soda --help`で現在の操作を確認できます。

## HTTPS/WSSとLAN

公開先のDNS名/IPに有効なcertificate chainと対応する秘密鍵を明示します。証明書の発行やDNS設定は利用者が行います。

```sh
./target/release/soda serve --state-dir "$HOME/.local/state/sodashitsu-rust" \
  --listen 0.0.0.0:8443 --tls-cert /absolute/server-chain.pem \
  --tls-key /absolute/server.key --tls-host soda.example.test
```

TLSの3種類の引数は一組です。`--tls-host`は1〜8個で、最初がready URLに使われます。小文字ASCIIの通常DNS名か正規形IPを指定し、IPv6は`::1`のように括弧・portなしで渡します。重複、wildcard、末尾dot、portやpathを含む値は拒否します。実portと組み合わせたHost/Originだけを許可し、443の標準表記はport省略も許可します。`--listen 0.0.0.0:0`でもready URLは明示した公開名と実portのHTTPSです。名前の到達性やDNS登録を起動時に確認する機能はありません。

cert/keyはそれぞれ256KiB以下の絶対パス・現在のUID所有regular fileとし、symlinkと読取り中の変更を拒否します。certはgroup/other書込み不可、keyはgroup/otherの全権限不可（例:600）です。PEM certificate chainは1〜8件、keyは対応する1件を指定します。不正素材/不一致はstate初期化より前に拒否します。TLS1.2/1.3、ALPNはHTTP/1.1です。TLS失敗時に平文へ切り替えません。

CLIは通常OSの信頼ストアを使い、certificate chain・hostname・有効期間を検証します。独自CAの場合は、各操作に`--ca-file /absolute/ca.pem`を付けます。この指定ではそのCAだけを信頼します。

```sh
./target/release/sodactl login --url https://soda.example.test:8443 --ca-file /absolute/ca.pem
```

CA fileは256KiB以下のregular fileで、group/other書込みとsymlink・変更を拒否します。HTTP URLへのCA指定、相対パス、不正素材は入力エラーです。検証を無効化するオプションはありません。明示したhostnameの証明書を用意し、接続先の到達性・firewallを利用環境に合わせて設定してください。

## CLIでログインして読む

以下のURLにはreadyの実portを使います。

```sh
export SODA_TOKEN='token_createdに表示されたtoken'
export SODA_SESSION="$(./target/release/sodactl login --url http://127.0.0.1:実port)"
unset SODA_TOKEN
./target/release/sodactl session --url http://127.0.0.1:実port
./target/release/sodactl state --url http://127.0.0.1:実port
./target/release/sodactl logout --url http://127.0.0.1:実port
unset SODA_SESSION
```

loginだけはsession secretをstdoutへ1行出し、ほかはJSONです。資格情報をコマンド引数へ渡すオプションはありません。CLIはHTTPS、またはIP literalのloopback HTTPを使用します。URLのuserinfo/query/fragment/非root path、平文LAN、その他scheme、port 0を拒否します。proxy・redirect・retryを使わず、総期限10秒、応答4MiB+8KiB以内です。token/sessionは復号32byteと再符号化の一致を通信前に確認します。

成功0、引数・環境不備2、認証拒否3、通信や不正応答1です。既存の`debug frame-inspect`/`debug line-inspect`も使えます。

## 停止・再起動・資格情報の更新

Ctrl-C/SIGTERMで新規受付を止め、接続と受理済み認証保存の完了を待ちます。通常停止で同じstate-dirを指定して再起動すると、同じcurrent状態と有効なsessionを読みます。tokenを失った場合は、サーバーを停止してから明示的に更新します。

```sh
./target/release/soda token reset --state-dir "$HOME/.local/state/sodashitsu-rust"
```

成功すると新tokenをstdoutへ1回出します。従来のsessionは無効になります。稼働serverと同じstateへの管理更新は拒否し、所有を横取りしません。不正auth保存をこの操作で救済する機能はありません。

サーバーの所有競合は終了コード4、入力不備2、保存・bind・停止未完了などは1です。10秒のdrainを超えた停止は未完了として扱い、保存成功や取消完了とは表示しません。開始済みOS syscallの強制停止やpower-loss時のfsync耐久性は保証していません。

## Current HTTP/WebSocket

| 操作 | 認証 | 結果 |
|---|---|---|
| GET `/health` | 不要 | product/api_version/ready |
| POST `/api/v1/login` | tokenのJSON | authenticated:true、session Cookie |
| POST `/api/v1/logout` | session Cookie | authenticated:false、Cookie解除 |
| GET `/api/v1/session` | session Cookie | authenticated:true |
| GET `/api/v1/state` | session Cookie | schema_version:1のSessionDocument |
| GET `/api/v1/ws` | session Cookie | subprotocol `soda.v1` |

login bodyは`{"token":"現在のtoken"}`だけ、logout bodyは空です。Cookieは`HttpOnly; SameSite=Strict; Path=/`です。HTTPSではset/clearの両方にSecureを付け、平文loopbackでは付けません。平文のHostは実bind authority、Originがある場合は同じhttp originだけを認めます。HTTPSでは明示した公開hostと実portの集合をHost/Originに許可し、bind IPを暗黙追加しません。native clientのOrigin省略で認証が省略されることはありません。複数Cookie header、同名Cookie重複、queryによるcredentialは受理しません。

接続直後に`{"event":"welcome","connection_id":"UUID"}`が届きます。WSのJSON text要求は`{"id":1,"method":"state_read"}`、応答は`{"id":1,"result":SessionDocument}`です。未知field/method、不正message、binary入力には操作を割り当てません。logout/失効/停止でpending/active接続を閉じ、後続操作を認めません。すでにOSへ渡した送信bytesの撤回はできません。

TCP全体64接続、pending/active WS合計32。TLS handshakeはこのTCP枠を保持し、専用同時8枠・5秒までです。満杯/失敗した接続だけを閉じ、停止時には待機handshakeも中断します。HTTP header16KiB/64件/buffer32KiB、body8KiB、header読み5秒/body5秒/handler10秒/接続全体20秒。普通のHTTP応答は接続を閉じ、WSの101ではUpgradeを保ちます。WS入力message/frame最大16KiB（pane_input以外のJSON textは1KiB）/readbuffer4KiB/writebuffer0、最大write4MiB+8KiB、送信3秒/idle60秒。loginはglobal8件/秒、WS queryはconnection20件/秒、pane_inputは別枠240件/秒です。これらは資源予算で、実RSS/PSSの上限ではありません。

## ワークスペースとPTYの操作

全操作に現在のsession Cookieを使用します。UUIDは完全な小文字のUUIDで指定します。ワークスペース作成は通常の1tab/1paneを作り、明示したcwdとprogramを実PTYで起動します。cwdとshellは4KiB以下の絶対パスで、shellはprogram pathだけです。文字列のshell評価・PATH検索・argv分割は行いません。

| 操作 | 入力 | 成功 |
|---|---|---|
| POST `/api/v1/workspaces` | JSON `{cwd,shell}` | 201 `{workspace_id,tab_id,pane_id}` |
| DELETE `/api/v1/workspaces/{id}` | 空body | 200 `{removed:true}` |
| GET `/api/v1/panes/{id}` | 空body | 200 現在の状態と表示文字列 |
| GET `/api/v1/panes/{id}/status` | 空body | 200 textをコピーしない状態・run_id・exit |
| POST `/api/v1/panes/{id}/start` | 空body | 200 `{started:true}` |
| POST `/api/v1/panes/{id}/stop` | 空body | 200 `{stopped:true,exit:...}` |
| POST `/api/v1/panes/{id}/input` | `application/octet-stream`、1〜8192bytes | 202 `{accepted_bytes:N}` |
| POST `/api/v1/panes/{id}/resize` | JSON `{cols,rows,pixel_width,pixel_height}` | 200 `{resized:true}` |

input/resize/stopには、現在のWSから受け取った`Soda-Connection-Id`とstatus照会の`Soda-Run-Id`をheaderに指定します。同じsession Cookieに属する生存中の接続だけを認め、切断・失効後は401、同UUIDのstop/start後など別runへの操作は409です。queue/owner実行前にも再確認します。start/createは新runを起こす通常操作です。

JSONは`application/json`で送り、未知fieldを拒否します。inputの202はPTY queueへの受理で、プログラムが実際に読んだことを保証しません。Full/容量不足は429で未受理です。resizeはcols2以上、rows1以上のnative geometry/cell予算内にし、pixelは両0（不明）か両方正で指定します。片方だけ0やcell sizeが0になる値は拒否します。

Python標準ライブラリで作成する例です。sessionは環境変数から読み、コマンド引数に渡しません。独自CAの場合は`ssl.create_default_context(cafile="/absolute/ca.pem")`を使います。

```python
import json, os, ssl, urllib.request
base = "https://soda.example.test:8443"
request = urllib.request.Request(
    base + "/api/v1/workspaces",
    data=json.dumps({"cwd": "/absolute/project", "shell": "/bin/sh"}).encode(),
    headers={"Content-Type": "application/json",
             "Cookie": "soda_rust_session=" + os.environ["SODA_SESSION"]},
    method="POST",
)
opener = urllib.request.build_opener(
    urllib.request.ProxyHandler({}),
    urllib.request.HTTPSHandler(context=ssl.create_default_context()),
)
with opener.open(request, timeout=10) as response:
    print(json.load(response))
```

paneの取得結果はpane_id/run_id/status/pid/exit/terminal/errorです。run_idは起動ごとに新しいUUID、statusはnot_running/running/exited/failedです。terminalはcols/rows/cursor/screen/titleとalternate/bracketed_paste/application_cursorを持ちます。screenは現在表示されている行の文字列で、色・全履歴を復元するstream snapshotではありません。screen合計512KiB、JSON応答2MiBを超えた場合は413で取得を拒否し、PTY自体は動作を継続します。色・全履歴を含む描画snapshotは下記のWS購読で取得します。

最大64pane slot（保存済み未起動も含む）、操作queue32件、起動処理枠2です。起動済みpaneのstartは409、存在しないUUIDは404、不正入力400、起動/保存/回収失敗は503です。停止は直接の子の回収とIO終了を確認し、終了不明を成功扱いしません。同期描画はidle期限とEOFで確定し、終了前の最後の文字列を保持します。

新規workspaceは子を所有してからcurrent domainを保存し、保存成功後に一覧へ公開します。失敗時は子を停止します。削除は対象の子を停止・観測してから保存/公開します。呼出し側の切断だけで受理済みの保存や起動を放棄しません。停止要求ではaccepted処理と子・保存をsettleしてから完了します。通常再起動で同じUUID/configを読み、明示startで新しいprocessを起こします。logoutはworkspaceを削除する操作ではありません。

## 保存と確認範囲

state-dirはowner private、`auth.json`/`session.json`/`server.lock`はgroup/other権限を拒否します。`server.lock`は全process寿命のflockで所有し、pidや古さから横取りせず、unlinkもしません。crash後はOSによるlock解除を使います。同UID/rootの非協調writerを隔離するsandboxではありません。

保存はnative typed読取りとatomic renameです。認証とdomainは同じ直列writerを使い、通常の同時保存を競合故障にしません。IO worker自身がprocess leaseを保持し、HTTP待機が切断されても受理済みauth処理を失いません。保存不明・失敗はserver faultとして受付を閉じます。`wait_stopped`でauth worker自体をjoinしてから所有を解放します。

```sh
./scripts/smoke --server
```

この確認はrelease binary/CLIを独立tempとportで起動し、HTTP/WS/失効、通常再起動、offline更新、所有競合、SIGTERM、試験processのcrash後再起動、不正非上書き、平文LAN拒否に加え、独立CAでのHTTPS/WSS・CLI検証・Secure・CA/hostname拒否・TLS停止を検証します。opensslコマンドは試験素材の生成だけに必要です。実資格情報や稼働環境を使いません。実workspace/PTY lifecycleもHTTPSから確認します。継続WSのcurrent契約は下記。Vue画面・正式製品性能・他OS・実LAN環境は未検証/未接続で、親計画を継続します。

## 端末の継続配信と再接続

WSで`{"id":2,"method":"pane_subscribe","params":{"pane_id":"UUID","run_id":"UUID"}}`を送り購読します。接続あたり8paneまでです。最初のsnapshot送信後にrequestのresultが届きます。解除は`pane_unsubscribe`と`params:{pane_id}`、keepaliveはparamsなしの`ping`です。通常の要求は20件/秒、pane_inputは別枠240件/秒です。入力message/frameは最大16KiBで、pane_input以外はJSON text1KiBまでです。

端末更新は`terminal_begin`→0個以上の`terminal_rows`→`terminal_commit`のtransactionです。すべてにpane_id/run_id/sequenceを含み、beginのbase_sequenceがnullなら新しい全snapshot、そうでなければ直前commitとの一致を検証します。sequenceはrun内u64の10進文字列です。beginは寸法・両bufferのhistory/cursor/行key順・active buffer・cursor形/表示/blink・input modes・host_palette（基準RGB/256色）・palette overrides・limits（現在の寸法/cell/履歴上限）・title/cwd/progressを含みます。rowsは新しい行keyだけを渡し、commitで画面全体を一度に切り替え、参照外の行を捨てます。途中transactionを表示したり次のbaseとして使ったりしません。

行はtext（UTF8文字列1本）、cells（columnごとの`byte_length << 2 | width`、widthは0/1/2）、styles（開始column/style/hyperlink）、wrappedです。default/256色/RGB/意味付き色、下線5種、通常SGR属性をnative flag数値から独立に表します。keyはopaqueな描画cache参照であり、workspace/pane等のUUIDではありません。native parserはserverの1個だけで、clientはapp VTを再解析しません。途中UTF8/VT/REP/syncは同じserver parserで続行し、確定描画状態だけを送ります。

commit適用後、`{"id":0,"method":"pane_ack","params":{"pane_id":"UUID","run_id":"UUID","sequence":"受信sequence"}}`を返します。ACKにreplyはありません。paneごと未ACKのtransactionは1個だけで、待機中は最新状態へまとめます。ACKは同じpane/run/sequenceだけを認め、重複・古い/未来のACKは1008で閉じます。ACKは通常query rateの対象外で、送信済transaction数により有界です。ACK3秒超過や送信/観測限界は1013で閉じ、再接続してsnapshotから開始します。clientのアプリ処理が遅くても無限の出力queueを作りません。

配信は最大約30fps、terminal frame1MiB、transaction16MiB、送信transaction3秒。copied row payloadはpane16MiB/server共有128MiBで、行はArc共有し最後の参照までchargeを保ちます。購読なしでは描画cacheを保持しません。これはallocator/RSSのhard capではありません。観測失敗はPTYを停止しません。domain変更は保存成功後の`state_changed`として現在のSessionDocumentを配信します。終了時は最後の画面commitにexit/errorを含みます。

切断はPTYの停止・削除を意味しません。再接続は新しいconnection UUIDと現在のrunを照会して購読し直します。旧接続の入力を自動再送しません。text観測が413でも`/status`でrunを取得できます。通常server再起動では保存UUID/configを維持し、明示startで新しいrunを作ります。旧Nodeのprocess/stateを引き継ぐ経路はありません。clientからのCloseはlibraryが用意した応答を期限付きでflushします。

Vue/TUIのcurrent描画adapter、画像/IME/clipboardの全機能、正式OS/製品性能は後続の受入です。診断用binary frameとは別の通常JSON購読契約で、旧wireの別名ではありません。

端末入力は同じWSで`{"id":3,"method":"pane_input","params":{"pane_id":"UUID","run_id":"UUID","data_base64":"base64url no-padding"}}`を送れます。raw1〜8192bytesだけを受理し、canonicalでないbase64url/空/上限超過/未知fieldを拒否します。同じsocketのcurrent session/connectionと指定runをHub/ownerでも検証し、成功は`result:{accepted_bytes:N}`です。HTTP入力と同じくqueue受理で、子が読んだ保証ではありません。入力だけ240件/秒、通常queryは20件/秒です。受理した操作の返答を3秒で確認できなければ`error:{code:"outcome_unknown"}`を返し、accepted job自体はownerが完了まで保持します。結果不明を未受理や成功に読み替えず、入力を自動再送しません。

## ブラウザ画面

readyのURLからRustに埋め込まれたVue画面を利用できる。現在の対応範囲、ログイン、ワークスペースと端末の操作、入力・再接続、ビルド・試験は[ブラウザ画面](web.md)を参照する。配信は固定のpublic asset whitelistのみで、任意パスのファイルを公開しない。
