# 仕様: native HTTPS/WSS

## 概要 / 設計方針
現在のServer/HTTP/WS/authを直接TLS化。ConfigにOption<TlsConfig{certificate:PathBuf,private_key:PathBuf,hosts:Vec<String>}>を追加。Noneは通常plainloopback、Someは任意bind。旧reader/alias/fallbackなし。証明書は利用者管理、OS/client trustを使う。

## 依拠する既存の事実
research F1–F7のactual source参照。Config/Sharedはruntime/mod.rs、TCP permitはtransport.rs SocketIo、Cookie生成はhttp.rs、CLIはclient.rs endpoint/request、素材の同FD検査はpersist/file.rs BoundedFile、accepted所有はauth/state.rs workerとstorage.rs settle。新TLS層だけ未実装。

## 対象範囲
server/runtime TLSモジュール・transport/HTTP/Config、soda binary/current Config producers、sodactl client/currentCLI tests、Cargo/lock、実TLS試験/production smoke/docs/親進捗。約20file以内、実PTYは次work。

## インターフェース / 設定
- soda serve --state-dir ABS [--listen IP:PORT] [--tls-cert ABS --tls-key ABS --tls-host HOST ...]。TLS3種は一組、cert/key各一回、hosts1..8。port0可、readyは先頭hostと実portのhttps。resetにはTLS flag不可。plainはIPloopbackのみ。
- hostsはASCII小文字の通常DNS（各label1..63、全体253以下、先頭末尾英数字、内部英数字/hyphen、末尾dot無し）またはIPliteral。IPv6はbare入力しauthorityで[]。wildcard/port/path/空/重複/制御は拒否。bindany/IPを暗黙追加しない。HTTPSはscheme/host/実portを厳密照合、Host/Origin集合max8。同集合のOriginは許可、noOrigin nativeは認証必須。既定443は明示:443と省略の両方を正規許可する。
- sodactl login|session|state|logout --url URL [--ca-file ABS]。HTTPは現行loopback、HTTPSはDNS/IP可、userinfo/query/fragment/nonroot/port0/control拒否。CAはHTTPSだけ、max256KiB/regular/no symlink/変更検査を行い明示CAのみ信頼。未指定はOS trust。TLS providerは単一用途CLI processでringをexplicit installして選び、検証/期限/hostnameは常時有効。no_proxy/redirectnone/retrynever/HTTP1/10s/response上限を維持、秘密はenv/明示結果のみ。

## 振る舞い / 所有
1 Config形/host検査→素材IOを有限pool2/5sで完了→TLS構築→StateFiles preflight/lease→bind→current auth/domain初期化→manager→ready。cert/keyはabsoluteで同FD/currentuid/regular、certはgroupotherswrite拒否、keyはgroupothers全拒否。各256KiB、chain1..8/keyちょうど1。nonreadable/changed/invalid/mismatchはInvalidConfig、private内容/パス/PEMをエラーへ含めずstate生成しない。IO workerはcancel後も自分のpermit/FDを所有、開始IOの結果はsettlement後に返す。
2 rustls0.23.46 std/ring/tls12、tokio-rustls0.26.6 ring/tls12、default無効。safe TLS1.2/1.3、no client certificate、ALPN http/1.1、earlydata/sessioncache/ticketsを不用に有効化しない。秘密鍵raw bufferはdecode後zeroize。通常PEMはpki-types reexport、追加PEM依存なし。
3 TCP64枠をSocketIoで所有。TLSは別8handshake枠をtry取得（満杯はclose）、handshake5s/stopwatch優先/Running再確認。TLS失敗は当該接続のみ閉じる。成功時handshake枠を返し、Box<TlsStream<SocketIo>>をgeneric HTTP connectionへ渡す。TCP枠はupgrade/WS完了まで残る。plainも同じHTTP関数で旧別経路を持たない。
4 Sharedはauthorities/origins集合、primary origin、secure bool。HTTPとWSが共通Host-Origin middlewareを通り、Cookie set/clearともsecure flag。絶対URI schemeとauthorityも集合と照合。auth/domain/保存formatの変更なし。
5 停止は既存managerのJoinSet+Clients+authworker+IO settlement。TLS待ちもstopで閉じ、最終TCP64/handshake8枠の返却を検査。Drop/cold abortでもIO所有が残らない。stalled相手にshutdownが5s待つ設計にしない。

## エラー処理 / 異常系
TLS素材/設定エラーはInvalidConfig（CLI引数2）、handshake拒否は通常connection終了でserver faultにしない。client検証失敗は固定NetworkError1、認証401は3、入力/CA不正は2。privatekeyやtokenを通常診断へ反射しない。TLS→HTTP fallback、insecure flag、自動cert発行、旧Node設定の推測なし。

## ドメイン固有の考慮
同一current保存/UUID/credentialを通常再起動で維持。protocol state_read/APIv1は変更せず、accepted login保存/失効/leaseの所有を現行と共有。Node/Python/Vueの移行adapter不要。正式性能/他OSを完了扱いしない。

## 受け入れ基準との対応
- AC1: fixtureで生成した独立CA/cert/keyとlocalhost/IP/port0、release子processを入力にHTTPS/WSS/ready/通常restart/plainloopbackを検証。
- AC2: fixtureの異常PEM/mismatch/permission/link/超過とHost-Origin/絶対URI/secure cookie、既存current state bytesを入力に非上書き・非漏洩/拒否を検証。
- AC3: ownedCA/別CA/不一致hostname・CLI env secret/現在のcookieを入力に検証済TLS/HTTP/WS失効と正負を確認。insecureオプションは無い。
- AC4: ownedTCP peers/部分ClientHello/閉じた接続/stop通知を入力に8handshake/64TCP/deadline/drop/stopと復帰を検証。既存accepted auth保存試験を維持。
- AC5: current成果物にscoped試験/compiler/clippy/fmt、重要taskcheck/cross、committed外部15smoke/fresh finalとlocal commitsを適用。親T4受入後PTYを続行。
