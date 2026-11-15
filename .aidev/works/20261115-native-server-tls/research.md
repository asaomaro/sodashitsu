# 調査: native TLS transport

## 調査の問い
既存IO/Host/CLIへの直結点、通常TLSと有界handshake、依存provider/PEM/trust/API。

## 判明した事実 / root一次照合
- F1: runtime/mod.rs Config::validate はloopback限定、Sharedは単一authority/origin、Server::startはStateFiles→bind→auth。transport.rs SocketIoが64枠のpermitを所有しHTTP upgrade後も保持。connectionは20s、HTTPheader5s/16KiB/64、WS guard32。TLSはSocketIoの上へ積めば所有を壊さない。HTTP1 keepalive=falseはupgradeを壊すため変更不可（前startup probe実証）。
- F2: runtime/http.rs valid_originとbuild_set/build_clearはhttp/非Secure固定、bin/soda.rs parseはTLS設定なし。sodactl/src/client.rs endpointはloopbackHTTP限定、no_proxy/redirectnone/retrynever/10s/chunkcapを持つ。全Config literalを同時更新する。
- F3: persist/src/file.rs BoundedFile::open/ReadPolicy は同FD/型/uid/mode/容量を検査（読取り後のpath metadata一致はTLS側で追加）する。operation poolは1..2枠、Context/Outcome/settledは開始IOを所有する。TLS startup素材を新しい有限poolでreadonly検査し、state作成前に完了させられる。current storage.rs settleと同じOutcome処理が使える。
- F4: rootが公式 https://docs.rs/tokio-rustls/0.26.6/tokio_rustls/ とregistry src/server.rsを直読。tokio-rustls0.26.6(MIT OR Apache-2.0,MSRV1.71)はrustls0.23系、defaultはawsLC/log/tls12。defaultを外してring/tls12を選択できる。TLS streamはflush必須でHyper/TokioIo経由のAsyncWriteで処理する。
- F5: https://docs.rs/rustls/0.23.46/rustls/ とregistry src/server/builder.rsをroot直読。rustls0.23.46(Apache-2.0 OR ISC OR MIT,MSRV1.71)はexplicit providerとsafe versionsが使え、with_single_certが秘密鍵とleafのpublic key一致を検証する。TLS1.2/1.3を通常採用、ALPNはhttp/1.1。certのchain/期限/hostname検証はclient側。
- F6: registry rustls-pki-types1.16.0/src/pem.rsとlib.rsをroot直読（MIT OR Apache-2.0/MSRV1.60）。rustls reexportのPemObjectで証明書列とprivate keyをdecodeでき、別pemfile依存は不要。from_pem_sliceは最初だけなのでiterを使用しcert数/秘密鍵数を検査する。
- F7: reqwest0.13.5 registry Cargo.toml/src/async_impl/client.rs/src/tls.rsをroot直読。rustls-no-providerで通常OS trustとrustlsを有効にしringをexplicit指定できる。tls_certs_onlyは明示CAだけのtrust、tls_certs_mergeはOS trustと併合。標準検証を維持してinsecure APIは使わない。公開CLIは通常OS trust、--ca-file時はonlyを選ぶ。

## 実装アンカー
A1 crates/server/src/runtime/{mod,transport,http,storage}.rs のConfig/Shared/start/SocketIo/connection/valid_origin/settle、new tls.rs。A2 crates/server/src/bin/soda.rs parse/USAGE、crates/server/tests/runtime.rsとunit Config producers。A3 crates/sodactl/src/client.rs endpoint/request/runとmain.rs USAGE/tests。A4 Cargo.toml/lock、scripts/smoke_server.py とsmoke入口、docs/server-runtime.md/server-auth.md/README/親tasks/progress。

## 実現性 / 実装時の注意
隔離manifest /tmp/soda-native-tls-probe-7u5rderm でexact依存/provider/PEM/reqwest builderを確認。結果はresearch/probe.logへ保存する。既存state/lease/auth intentとWS guardは変更しない。TLS handshakeも64TCP枠を所有し、専用8枠/5s/stop監視で有限化。外部live/real credentialは触らない。正式性能は未測定。

## designへの申し送り
明示TLS configかplainloopback。公開host集合max8/primary先頭、portはbind実port。HTTPS host/originはexplicit集合のみでunknownbindは加えない。CAは任意明示、CLI insecureなし。同期証明書loadをexecutor上に置かず開始IOのsettlementを待つ。一般PEM/VT/JSONは通常機能であり旧application互換処理を復活させない。
