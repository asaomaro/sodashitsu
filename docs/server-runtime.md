# Nativeサーバーの起動とCLI

Linuxで、新規状態のRustサーバーを起動できます。認証、ワークスペースの作成と保存、実PTYの起動・入出力・サイズ変更・停止、HTTPによる表示文字列の読み取り、WSによる描画と再接続を提供します。HTTPS/WSSには証明書を指定します。`soda serve` で読み戻したペインは未起動から始まり、ペインの明示起動で同じUUIDの新しいプロセスを作ります。

## 起動

```sh
cargo build --release --locked --bins -p sodashitsu-server -p sodactl
./target/release/soda serve --state-dir "$HOME/.local/state/sodashitsu-rust" --listen 127.0.0.1:0
```

state-dirは絶対パスで明示します。新規missing状態だけを初期化し、既存の不正形式・未知版・不正な権限は修復せず拒否します。`--listen`省略時も`127.0.0.1:0`です。port 0はOSが空きportを選び、stdoutの`{"event":"ready","api_version":1,"url":"http://127.0.0.1:実port"}`で知らせます。成功ready以前には接続先を表示しません。

最初に資格情報を作成したときだけ、stderrの`token_created`にログイン用tokenを表示します。通常の再起動で再表示・再生成しません。token/sessionは32byteのcanonical base64url（43文字）、ディスクにはSHA-256 verifierだけを保存します。この明示出力を共有ログに保存しないでください。

Linuxの端末からは、引数なしの `soda` でサーバーを自動起動して作業を始められます。 [端末版の起動](tui.md#端末版を開く)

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

## ペインの内側から現在の実行を確認する

Linux で `soda serve` が起動した端末から、PATH にある `sodactl` を実行します。

```sh
sodactl pane status --current
```

成功すると JSON の `result` に `pane_id`、`run_id`、`status: "running"` が入り、終了コードは0です。追加の引数を渡すと2、接続・認証・対象の照合に失敗すると1になり、エラーは標準エラーへ出ます。通常のログインと接続先 URL は不要です。

サーバーは Linux のローカル Unix ソケットで OS ユーザーと端末の現在の実行を照合します。サーバーの起動と端末の実行ごとに接続に必要な値が変わります。ペインの中へ渡した `SODA_PANE_CAPABILITY` はその実行の認証材です。ログや環境のダンプに含めないでください。同じ OS アカウント下でこの値を読み取れるプロセスは、同じ実行として状態確認とフック報告ができます。

エージェントの開始・終了フックも現在の実行に結び付きます。[Claude Code と Codex の会話報告](agent-reports.md)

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

TCP全体64接続、pending/active WS合計32。TLS handshakeはこのTCP枠を保持し、専用同時8枠・5秒までです。満杯/失敗した接続だけを閉じ、停止時には待機handshakeも中断します。HTTP header16KiB/64件/buffer32KiB、bodyは既定8KiB（登録編集の明示POSTだけ認証/実画面接続を本文前に確認し128KiB）、header読み5秒/body5秒/handler10秒/接続全体20秒。普通のHTTP応答は接続を閉じ、WSの101ではUpgradeを保ちます。WS入力message/frame最大16KiB（pane_input以外のJSON textは1KiB）/readbuffer4KiB/writebuffer0、最大write4MiB+8KiB、送信3秒/idle60秒。loginはglobal8件/秒、WS queryはconnection20件/秒、pane_inputは別枠240件/秒です。これらは資源予算で、実RSS/PSSの上限ではありません。

通常の管理WSへ `{"id":1,"method":"graph_read"}` を送ると、現行のローカルワークスペース、タブ、ペインを保存順で読み取れます。稼働中の端末は同じrunのUUIDと報告済みの担当・子の件数を返します。停止中の端末と拡張アプリの実行情報、未取得の子の件数は `null`、取得済みの空の件数は `0` です。観測後に構成が変わった場合は、次の要求で更新を取得できます。

ローカル端末の線設定を読むには `graph_links_get` を引数なしで送ります。変更には `graph_links_update` を使い、読取り結果の `revision` を `base_revision` に渡します。操作は1〜64件をまとめられます。同じ改訂を他の接続が先に更新した場合は `revision_conflict` が返ります。現在の状態を取得し直してから変更してください。

Claude Codeの分岐元を読むには、通常管理WebSocketで引数なしの `graph_fork_origins_get` を送ります。`revision` と、`source_pane_id`・`child_pane_id` を持つ `origins` を返します。記録は通常の再起動後も残り、両端末が現在の構成にある間だけ取得できます。更新には `graph_settings_watch` の確定改訂を使えます。注記による自動配送は行いません。

```json
{"id":2,"method":"graph_links_update","params":{"base_revision":0,"operations":[{"op":"pause_all","paused":true}]}}
```

`add` は `from`、`to`、`rule`、`limit`、`edit` は `id`、`rule`、`limit` を指定します。`remove` と `pause_link` は線の完全なUUIDを使い、`pause_link` と `pause_all` は `paused` を指定します。両端に同じサーバーの端末ペインの完全なUUIDを渡してください。線種は `trigger`、`supervise`、`approval` です。この入口で管理するのは連携の設定です。保存中に返事が途切れた場合は、再接続して現在の改訂と設定を確認できます。

ブラウザーではローカルの「連携グラフ」から「線の管理」を開きます。「線を更新」で設定と端末一覧を読み直せます。同名の端末は所属と短縮UUIDで区別できます。停止中の端末も選べます。別の画面から同じ線を編集すると、変更項目が重ならない場合は両方を保存します。同じ項目に異なる変更があれば、編集内容と最新値を表示して確認を求めます。閉じる前に送信した変更の結果は、開き直した画面で確認できます。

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

WSで`{"id":2,"method":"pane_subscribe","params":{"pane_id":"UUID","run_id":"UUID"}}`を送り購読します。接続あたり64paneまでです。subscribe成功のresultが先に届き、初回snapshotは通常の配信順で届きます。端末transactionは接続全体で1件だけACK待ちとし、ACK後に次のpaneを巡回します。遅い描画がペイン数分積み重なる送信queueを作りません。unsubscribeは該当paneのACK待ちも解除します。解除は`pane_unsubscribe`と`params:{pane_id}`、keepaliveはparamsなしの`ping`です。通常の要求は20件/秒、pane_inputは別枠240件/秒です。入力message/frameは最大16KiBで、pane_input以外はJSON text1KiBまでです。

端末更新は`terminal_begin`→0個以上の`terminal_rows`→`terminal_commit`のtransactionです。すべてにpane_id/run_id/sequenceを含み、beginのbase_sequenceがnullなら新しい全snapshot、そうでなければ直前commitとの一致を検証します。sequenceはrun内u64の10進文字列です。beginは寸法・両bufferのhistory/cursor/行key順・active buffer・cursor形/表示/blink・input modes・host_palette（基準RGB/256色）・palette overrides・limits（現在の寸法/cell/履歴上限）・title/cwd/progressを含みます。rowsは新しい行keyだけを渡し、commitで画面全体を一度に切り替え、参照外の行を捨てます。途中transactionを表示したり次のbaseとして使ったりしません。

行はtext（UTF8文字列1本）、cells（columnごとの`byte_length << 2 | width`、widthは0/1/2）、styles（開始column/style/hyperlink）、wrappedです。default/256色/RGB/意味付き色、下線5種、通常SGR属性をnative flag数値から独立に表します。keyはopaqueな描画cache参照であり、workspace/pane等のUUIDではありません。native parserはserverの1個だけで、clientはapp VTを再解析しません。途中UTF8/VT/REP/syncは同じserver parserで続行し、確定描画状態だけを送ります。

commit適用後、`{"id":0,"method":"pane_ack","params":{"pane_id":"UUID","run_id":"UUID","sequence":"受信sequence"}}`を返します。ACKにreplyはありません。paneごと未ACKのtransactionは1個だけで、待機中は最新状態へまとめます。ACKは同じpane/run/sequenceだけを認め、重複・古い/未来のACKは1008で閉じます。ACKは通常query rateの対象外で、送信済transaction数により有界です。ACK3秒超過や送信/観測限界は1013で閉じ、再接続してsnapshotから開始します。clientのアプリ処理が遅くても無限の出力queueを作りません。

配信は最大約30fps、terminal frame1MiB、transaction16MiB、送信transaction3秒。copied row payloadはpane16MiB/server共有128MiBで、行はArc共有し最後の参照までchargeを保ちます。購読なしでは描画cacheを保持しません。これはallocator/RSSのhard capではありません。観測失敗はPTYを停止しません。domain変更は保存成功後の`state_changed`として現在のSessionDocumentを配信します。終了時は最後の画面commitにexit/errorを含みます。

切断はPTYの停止・削除を意味しません。再接続は新しいconnection UUIDと現在のrunを照会して購読し直します。旧接続の入力を自動再送しません。text観測が413でも`/status`でrunを取得できます。通常server再起動では保存UUID/configを維持し、明示startで新しいrunを作ります。旧Nodeのprocess/stateを引き継ぐ経路はありません。clientからのCloseはlibraryが用意した応答を期限付きでflushします。

Vue/TUIのcurrent描画adapter、画像/IME/clipboardの全機能、正式OS/製品性能は後続の受入です。診断用binary frameとは別の通常JSON購読契約で、旧wireの別名ではありません。

端末入力は同じWSで`{"id":3,"method":"pane_input","params":{"pane_id":"UUID","run_id":"UUID","data_base64":"base64url no-padding"}}`を送れます。raw1〜8192bytesだけを受理し、canonicalでないbase64url/空/上限超過/未知fieldを拒否します。同じsocketのcurrent session/connectionと指定runをHub/ownerでも検証し、成功は`result:{accepted_bytes:N}`です。HTTP入力と同じくqueue受理で、子が読んだ保証ではありません。入力だけ240件/秒、通常queryは20件/秒です。受理した操作の返答を3秒で確認できなければ`error:{code:"outcome_unknown"}`を返し、accepted job自体はownerが完了まで保持します。結果不明を未受理や成功に読み替えず、入力を自動再送しません。

## ブラウザ画面

readyのURLからRustに埋め込まれたVue画面を利用できる。現在の対応範囲、ログイン、ワークスペースと端末の操作、入力・再接続、ビルド・試験は[ブラウザ画面](web.md)を参照する。配信は固定のpublic asset whitelistのみで、任意パスのファイルを公開しない。


ローカルのヘッダーの「連携グラフ」で、作業先とタブごとのペインを読み取れます。「更新」で現在の状態を取得し、ノードを選ぶと表示していた所属を照合してペインへ移動します。閉じるにはEscapeまたは「閉じる」を使います。

同じGitリポジトリーの本体やlinked worktreeを複数開くと、自由配置で各作業先の枠を一つの外枠にまとめます。見出しに代表の作業先とworktree数が出ます。同じworktreeを別の経路から開いた作業先は、代表以外を個別の枠で選べます。内側の枠を動かすと外枠も追従し、「全体を表示」は外枠を含めて画面に収めます。狭い画面では一覧から現在のペインを選べます。

外枠の見出しをドラッグすると、グループ内のペインを相対位置を保ったまま一括移動できます。Altを押すと細かく動かせ、Escで取り消せます。確定すると現在の所属と位置を確認し、別の画面にも反映します。一括移動には全ペインの配置が必要で、上限は64件です。

### 過去のセッションを再開する

Linuxのローカル画面で「セッション履歴」を開くと、保存されたClaude Code・Codex・GitHub Copilot CLIの会話を一覧できます。種類を選び、見出し・作業場所・IDで検索できます。行を選んで「別ペインで再開」を押すと、新しいタブの端末でその会話を開きます。表示される作業場所は記録時の場所です。再開先は現在のワークスペースに設定したプロジェクトを優先し、未設定なら元のペインの起動ディレクトリを使います。

Copilotは `COPILOT_HOME`、未指定なら `~/.copilot` の `session-state/UUID/events.jsonl` を読みます。通常の会話記録だけを一覧にし、子メッセージを見出しに使いません。再開時にも記録を開き直して確認します。一覧取得後に記録が削除されていたら再開できません。

元の端末はそのまま動きます。開始前に閉じると再開しません。一覧が一部だけの場合、空の場合、取得できない場合は画面に表示します。現在の端末がなくても一覧と検索を使えますが、再開には基準の端末が必要です。

開始後に接続が切れるなどして結果を確認できない場合は、画面の端末構成を確認してください。同じ操作は自動で再送されません。利用者が別の端末を選んだり、基準や接続が変わった場合は古い結果で移動しません。端末版の操作は [端末版の過去セッション](tui.md#過去のセッションを再開する) を参照してください。

### 同じ作業場所へのClaude CodeとCodexの会話分岐

Linuxのローカル端末を選び、操舵室の「会話を分岐…」を開きます。元の会話と行き先を確認し、「分岐する」を押すと子ペインが開きます。子が確認入力を待つときは「分岐先の端末を開く」から操作できます。確認画面を閉じても、同じ管理接続で準備の結果を通知します。

Linuxの通常管理WebSocketでは、`agent_fork_preview` と `agent_fork_start` に元の `workspace_id`、`pane_id`、`run_id` を送れます。確認は、現在のClaude CodeまたはCodexが報告した会話の種類 `engine`、短いIDと `preview_id`、または利用できない理由を返します。開始時に `preview_id` を送ると、同じ会話の報告と実体を確認した場合に分岐します。Codexの開始には確認IDが必須です。CLIも確認後にそのIDを送ります。[Claude Codeのフック設定](agent-reports.md#claude-code)・[Codexのフック設定](agent-reports.md#codex)

開始は同じ実ディレクトリに子ペインを分割し、子シェルが準備できたらClaude Codeには `--resume` と `--fork-session`、Codexには `fork UUID --cd DIR` を渡して会話を分岐します。`launched` はコマンドが子PTYへ届いた状態です。起動状況は子ペインで確認できます。`shell_not_ready` では子を開いたままにします。`cancelled` は送信前の中止で、子が残った場合はIDも返ります。`outcome_unknown` では新しいペインの状態を確認してから次の操作を行ってください。

`launched` の操作UUIDと子の `workspace_id`、`pane_id`、`run_id` を `agent_fork_status` に送ると、検知中（`detecting`）、検知済み（`detected`）、確認入力待ち（`awaiting_input`）、準備完了（`ready`）、または理由付きの `failed` を取得できます。確認は同じ子への起動コマンドを再送しません。通常管理接続を開き直しても、記録が保持されている間は照会できます。

通常管理セッションの `SODA_SESSION` を使うと、CLIからもLinuxのローカルにあるClaude CodeまたはCodexの会話を同じ作業ディレクトリで分岐できます。対象は元のpaneのUUID、または4文字以上で一意になるUUIDの先頭部分です。

```sh
sodactl agent fork TARGET --url http://127.0.0.1:4173 --json
```

既定では起動後に子の準備完了を最大11分待ちます。確認プロンプトが表示された場合は、子の端末で応答してください。`--timeout MS` で待ち時間を変更でき、`--no-wait` を付けると、起動が確認された時点で操作と子のUUIDを取得できます。子を確認した後に待ち時間を超えた場合、エラーにも子のUUIDが含まれます。

Linuxの端末版 `soda` では、現在のペインで `Ctrl+B` に続けて大文字の `F` を押すと、同じ作業ディレクトリへの分岐を確認できます。Enterで分岐、Escで開始前の確認を閉じます。起動が確認できると分岐先へ移り、子の確認入力を通常どおり送れます。

### Claude CodeとCodexのGit worktree分岐先の事前確認

Linuxの通常管理WebSocketで `agent_fork_worktree_preview` に元の `workspace_id`、`pane_id`、`run_id` と任意の `branch` を送ります。現在のClaude CodeまたはCodexの実作業ディレクトリからGitを調べ、`available` では短い会話IDと報告を識別する `preview_id`、Gitの情報を返します。

- `repo_root` は元のworktreeの根です。`repo_name` はGitの共通メタデータから決め、同じリポジトリのworktree間で共通です。`suggested_branch` は `worktree/…` の候補名です。
- `branch` を指定すると同名のローカルブランチの有無を `branch_exists`、予定する場所を `target_path`、その場所が既に使われているかを `target_occupied` で返します。未指定の場合、この3項目はnullです。
- `checkout_revision` はブランチを指定した確認時の作業ディレクトリ、Gitの位置、HEAD、ブランチ、作成先から計算します。ブランチが未指定の場合はnullです。
- 作成先はサーバーの `<state-dir>/worktrees/<repo_name>/<ブランチのスラグ>` です。スラグではASCII英数字を小文字にし、他の文字の連続をハイフンに畳みます。`dirty_count` は変更を読み取れた場合に件数を返し、読取り期限や現在のGit構成により数えられなければnullです。

`unavailable` の理由には、Git作業ツリーの外、コミットが存在しない、無効なブランチ名、ブランチ名の階層衝突、Gitの照会失敗が含まれます。Gitに登録が残った場所は、ディレクトリがなくても使用中と扱います。確認結果は取得時点の見込みです。この操作はリポジトリ、ブランチ、ファイル、ペインを変更しません。

作成を始めるには、同じ通常管理WebSocketで `agent_fork_worktree_start` に元の三つのUUID、`branch`、確認時の `preview_id` と `checkout_revision` を送ります。会話・作業場所・HEADが変わった場合は再確認してください。既存のブランチや使用中の作成先は拒否します。

元の会話がリポジトリのサブディレクトリで動いていても、新しいワークスペースは作成したworktreeのルートで開きます。Codexにはそのルートを `--cd` で渡します。元の未コミット変更は元の場所に残ります。

作成が確認できた応答は `checkout_created` で、`worktree_path` と、子を起動したかを示す `fork` を返します。子側の `launched`、`shell_not_ready`、`cancelled`、`outcome_unknown` は同じ場所への分岐と同じ意味です。作成済みのブランチとworktreeは接続が切れたり子を起動できなかったりした場合も残ります。Gitの効果が確定できなかった場合は予定した場所を `checkout_unconfirmed` で返します。

Gitを一度も起動できず、予定した場所を知らせる場合は `checkout_not_started` を返します。作成先を準備している途中で中断した場合は、空のディレクトリが残ることがあります。同じパスが使用中と報告されたら、現在の作成先を確認してから再試行してください。

作業場所を分岐先のClaude CodeまたはCodexへ知らせるには、`agent_fork_worktree_start` に `first_notice: true` を加えます。通知は確定したworktreeの場所と元のリポジトリを伝えます。初期値は `false` です。確認や認証の表示が消え、同じ子の空の入力欄が安定してから本文とEnterを一度送ります。Codexでは、さらに子の現行プロセスから元と異なる会話UUIDの報告が必要です。子を初めて識別する前に手動入力があった場合や、子や開始した接続が変わった場合は、その通知を打ち切ります。

通知の状態は通常管理の `agent_fork_notice_status` に、分岐の操作UUIDと記録済みの子の `workspace_id`、`pane_id`、`run_id` を渡して取得します。`off`、`waiting`、理由を持つ `skipped`、`sent`、`partial`、`outcome_unknown` を返します。子が終了した後や開始した接続を開き直した後も、保持期間内は記録を照会できます。通知の結果が部分的または不明でも、自動で再送しません。

CLIでは `sodactl agent fork TARGET --worktree BRANCH --url URL --json` を使います。現在の会話とGitの候補を点検してから開始し、出力に `worktree_path` を含めます。`--no-wait` と `--timeout MS` は同じ場所への分岐と共通です。Gitの作成が済んで子の起動や準備を確認できない場合、診断にも作成先が出ます。

CLIで最初の知らせを送るには、`--worktree BRANCH --first-notice` を指定します。準備状況に続いて通知結果を同じ接続で確認するため、`--no-wait` とは併用できません。起動確認から最長11分待機します。`--timeout MS` で短くできます。準備完了時の `--json` は `first_notice` に `status` と見送り理由がある場合の `reason` を追加します。通知結果の `outcome_unknown` は書込み結果が不明であること、`unavailable` はCLIで状態を確認できなかったことを示します。終了コードは分岐先の準備確認の結果を表します。

端末版で最初の知らせを送る手順は、会話分岐の操作を参照してください。 [端末版の会話分岐](tui.md#claude-codeとcodexの会話を分岐する)

Web画面では、LinuxのローカルのClaude CodeまたはCodex端末を選び、［会話を分岐…］で［新しいworktree］を選びます。候補のブランチ名を変更すると、作成先と競合を確認し直します。分岐の状況には作成先または予定パスが出ます。［分岐先の端末を開く］を押すと、確認済みの子の端末に移ります。

新しいworktreeで［最初の知らせを送る］を選ぶと、分岐先に元のフォルダのファイルを変更しないよう伝えます。チェックはダイアログを開くたびに外れた状態で始まります。通知の結果は分岐先の準備と別に表示されます。ダイアログを閉じたり子の端末を開いたりしても、同じ接続で追跡し、最後は画面に結果を出します。接続が切れたり接続先のPCを切り替えたりして結果を受け取れなかった場合は、その旨を表示します。

## タブとペイン構造の操作

認証済み `POST /api/v1/workspace-operations` にJSONを送る。各操作は現在の保存状態へ直列適用し、成功は200。共通で `op` が必須、UUIDは小文字の完全なnonnil表記のみ、未知fieldは拒否する。既存のCookie/Host/Origin/body8KiB制限を使用する。

| op | 必須field（op以外） | 成功body |
|---|---|---|
| add_tab | workspace_id, cwd, shell | {tab_id,pane_id} |
| split_pane | pane_id, direction, ratio, cwd, shell | {pane_id,split_id} |
| close_pane | pane_id | {closed:true} |
| close_tab | tab_id, expected_pane_ids（UUID配列かnull） | {closed:true} |
| focus_pane | pane_id | {updated:true} |
| rename_tab | tab_id, label | {updated:true} |
| rename_pane | pane_id, label（stringかnull） | {updated:true} |
| move_tab | tab_id, before_id（UUIDかnull） | {updated:true} |
| resize_split | split_id, ratio | {updated:true} |
| zoom_pane | pane_id, enabled（bool） | {updated:true} |

追加のcwd/shellは4KiB以下の絶対パスを明示する。新タブは末尾、新分割は元paneがfirst・新paneがsecond。directionはright/down、ratioはfirstの割合（0より大きく1より小さい有限数）。新paneへ焦点が移り、分割では拡大を解除する。起動失敗では構造を保存せず、保存失敗では生成した子を回収する。現在64paneまで（設定済みで未起動のpaneを含む）。木の深さ16/文書4MiB等のdomain予算も適用する。

closeは対象PTYを回収してから構造削除を保存する。最後のpane→tab→workspaceは連鎖して閉じ、空sessionから暗黙に端末を再生成しない。splitが不要になったら兄弟を昇格し残存UUIDを保つ。focused paneを消したら同tabの木の先頭、active tabを消したら同workspaceの先頭tabへ。背景操作で他workspaceのglobal focusは移さず、focused workspaceが消えたらglobal focusはnull。

move_tabは同workspaceの現行before_id直前へ移動、nullなら末尾。自身/他workspace/消えたanchorは拒否し、古い一括tab配列で他操作を上書きしない。labelはNUL禁止、domain上限16KiB（HTTP bodyは8KiB）。focus_paneはworkspace/tab/paneの焦点を揃え、別paneの拡大を解除。zoom_paneを有効にすると対象へ焦点、無効は対象自身が拡大中のときだけ解除する。

構造操作はworkspace削除同様に認証済みの明示intentで、run/CIDを要求しない。個別PTYの入力・resize・stopは従来のconnection/run fenceを維持する。受理後の呼び出し側切断は操作を取り消さない。timeout等で結果が不明なら再接続後state/statusを確認し、自動再送しない。

不正shape/UUID/比率/名前は400、対象/anchor不存在404、容量429、起動/保存失敗503。保存失敗は既存のfault停止へ移り、新mutationを拒否する。削除の保存に失敗した場合は旧構造を公開したまま、対象PTYは既に停止している場合がある。成功を偽らずshutdownで回収を完了する。通常再起動は保存された同UUID/構造を読み、paneはnot_running、明示startで新runを起こす。Node版の設定や実行中プロセスは取り込まない。

検証は `cargo test --locked -p sodashitsu-domain`、`cargo test --locked -p sodashitsu-server`、`./scripts/smoke --topology`。Vueのタブバー/空間分割表示への接続は後続工程。


`close_tab`の`expected_pane_ids`は必須のnullable field。配列を送ると現在のtab内pane UUID集合と完全一致する場合だけ閉じる（並び順は問わない）。増減していれば409で、PTY停止/保存を行わない。重複/nil/不正UUIDは拒否する。nullは現行tab全体を閉じる明示global操作。Webの確認画面は必ず確認した集合を送る。通知が遅れていても、キュー内の先行split等が完了した後の現在集合で照合する。409後の状態再取得は操作の再送ではない。SessionDocumentの保存schemaは変更しない。


## 現在の拡張登録を保存する

認証済みの`POST /api/v1/extension-registrations/read`でuserか既知workspaceのprojectを選び、現在文書とsource versionを取得します。`edit`へ新規operation UUID・同target・確認したversion・単一Entryのadd/replace/removeを送り、`operation`で同sessionの保持中結果を照会します。編集だけ、同じsessionの実native WS connection IDをheaderに要求します。

本文・応答の上限、project承認、競合、runへの影響と応答喪失後の手順は[現在登録のHTTP API](extensions-registration.md)を参照してください。現在の画面は有効/無効・承認等を管理でき、ヘッダー「拡張の登録」から現在の登録を追加・編集・削除できます。Node版の設定や実行中プロセスの引継ぎは行いません。
