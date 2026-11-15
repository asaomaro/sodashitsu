# Nativeサーバーの起動とCLI

Linuxで、新規状態のRustサーバーを起動できます。現在は認証、HTTP/WebSocketによる状態読取り、通常停止・再起動までの実装です。PTY、状態の編集、Vue/TUI、デスクトップは後続です。HTTPS/WSSは明示証明書で提供します。保存されたpaneがあっても、そのプログラムを起動したという意味にはなりません。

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

WSのJSON text要求は`{"id":1,"method":"state_read"}`、応答は`{"id":1,"result":SessionDocument}`です。未知field/method、不正message、binary入力には操作を割り当てません。logout/失効/停止でpending/active接続を閉じ、後続操作を認めません。すでにOSへ渡した送信bytesの撤回はできません。

TCP全体64接続、pending/active WS合計32。TLS handshakeはこのTCP枠を保持し、専用同時8枠・5秒までです。満杯/失敗した接続だけを閉じ、停止時には待機handshakeも中断します。HTTP header16KiB/64件/buffer32KiB、body8KiB、header読み5秒/body5秒/handler10秒/接続全体20秒。普通のHTTP応答は接続を閉じ、WSの101ではUpgradeを保ちます。WS入力message/frame各1KiB/readbuffer4KiB/writebuffer0、最大write4MiB+8KiB、送信3秒/idle60秒。loginはglobal8件/秒、WS queryはconnection20件/秒です。これらは資源予算で、実RSS/PSSの上限ではありません。

## 保存と確認範囲

state-dirはowner private、`auth.json`/`session.json`/`server.lock`はgroup/other権限を拒否します。`server.lock`は全process寿命のflockで所有し、pidや古さから横取りせず、unlinkもしません。crash後はOSによるlock解除を使います。同UID/rootの非協調writerを隔離するsandboxではありません。

保存はnative typed読取りとatomic renameです。IO worker自身がprocess leaseを保持し、HTTP待機が切断されても受理済みauth処理を失いません。保存不明・失敗はserver faultとして受付を閉じます。`wait_stopped`でauth worker自体をjoinしてから所有を解放します。

```sh
./scripts/smoke --server
```

この確認はrelease binary/CLIを独立tempとportで起動し、HTTP/WS/失効、通常再起動、offline更新、所有競合、SIGTERM、試験processのcrash後再起動、不正非上書き、平文LAN拒否に加え、独立CAでのHTTPS/WSS・CLI検証・Secure・CA/hostname拒否・TLS停止を検証します。opensslコマンドは試験素材の生成だけに必要です。実資格情報や稼働環境を使いません。正式製品性能・他OS・実LAN環境・PTY/Vueは未検証/未接続で、親計画を継続します。
