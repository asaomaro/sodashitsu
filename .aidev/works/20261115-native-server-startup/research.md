# 調査: native server startup

## 問い
実HTTP/WS/CLIを動かす現行依存と有限接続/取消所有、private state/単一process所有、current API/認証とshutdownの具体的接続。

## root一次確認 / 現状
- A1: crates/server/src/auth/{state,worker,ports,operation,data,cookies}.rs。AuthStorageはload/save Futureで、actorはaccepted requestをoneshot受取drop後も処理する。32intent上限、Initialize/EnsureToken/Login/Logout/ResetToken/PersistTouched/Shutdown、CookieNameのstrict canonical Secret/HttpOnly/SameSiteがある。ResetToken受付で同期失効fence、RevocationSinkでconnected clientへ通知。Shutdownはtouch後にworker loopを閉じる。save errorは全種類でstate.failedになるわけではないので、実IO adapterの異常を上位serverのsticky fault/停止へ伝える必要がある。
- A2: crates/domain/src/lib.rs SessionDocumentはschema_version1/typed Snapshot/UUID/4MiB/深さとentity検査を持つ。empty native document、parse/new/to_json、snapshot()がある。通常Serializeは未実装。readonly HTTP/WSへ渡す時はvalidated documentの現行Serializeを追加してtyped serdeを使える。旧raw JSON adapterは戻さない。
- A3: crates/persist/src/{file,atomic,operation,lock}.rs。OperationPoolとContextを所有し、ParentDir/BoundedFileは同FD/owner/mode/byte/parentidentityを検査。PreparedWriteはatomic rename、fsync耐久性の保証はない。取消monitor.settledとCommitInProgress.waitがあり、auth saveは最終結果まで待つ必要がある。LockLeaseは有限operation Contextを借りるためserver全寿命lockへ流用しない。既存extension store/approvalが参考だが、そのdomain型へserverを接続しない。
- A4: crates/sodactl/src/main.rsはdebug frame/lineのみ、16MiB入力/JSONエラー/終了コード。通常client機能は未実装。server Cargo defaultは空/feature auth、tokio1.54.1。native runtime/binary/client moduleを直接足す。元repoの旧CLI/parserは移さない。
- A5: [Axum0.8.9 source](https://docs.rs/axum/0.8.9/src/axum/serve/mod.rs.html)、registry src/serve/mod.rs/extract/ws.rsをroot直読。serveは設定を持たない簡易入口。WebSocketUpgradeはon_upgrade内でtokio::spawnし、read/write/message/frame bufferの既定が大きい/一部無制限。max_*を明示し、pending upgradeもguardで数える。axum wsはtokio-tungstenite0.29系を使うためprobe/client検証も0.29へ揃える（latest0.30と無用に二重にしない）。
- A6: [Hyper1.12 HTTP1 Builder](https://docs.rs/hyper/1.12.0/hyper/server/conn/http1/struct.Builder.html)とregistry server/conn/http1.rsをroot直読。header数/size/buffer/期限を設定でき、期限にはTimerが必要。Upgrade対応connectionにもgraceful_shutdownがあり、完了までpollが必要。hyper-util0.1.21 TowerToHyperServiceとTokioIo/Timerで既存Axum Routerを接続できる。
- A7: [Reqwest0.13.5 ClientBuilder](https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html)とregistry async_impl/client.rs/response.rsをroot直読。default featureはTLS/http2/proxy等を含む。default-features=falseでもHTTP clientとbounded chunk()を使える。no_proxy/redirect none/retry never/timeoutを明示し、credential入り要求を別経路へ自動再送しない。CLI URLは当面明示loopback HTTPだけ、TLSは次slice。
- A8: [RFC6455 10.1/10.2/10.4/10.5](https://datatracker.ietf.org/doc/html/rfc6455)をroot直読。Originはbrowser制約でありnonbrowserの認証にはならない。許可Origin確認、HTTP cookieによるauth、frame/再結合message両方の上限が必要。独自の現行policyとしてHost/Originをbound authorityと照合する。
- A9: nix0.31.3 registry fcntl.rs Flock<File>をroot直読。RAII flockとFileの所有が使える。server lifetimeはprivate state下の通常regular lockfileをnonblocking exclusive flockし、unlinks/stale時刻による所有横取りをしない形が候補。operation workerもArcで同じserver leaseを保持し、caller dropでprocess所有を早期解放しない。private dir/fileのmode/uid/リンクとidentityは別検査が必要。

## 依存 / isolated feasibility
rootがcargo infoと実registry sourceでversion/license/MSRVを確認。axum0.8.9 MIT/MSRV1.80、hyper1.12 MIT/1.63、hyper-util0.1.21 MIT/1.85、reqwest0.13.5 MIT-or-Apache2/1.85、tokio-tungstenite0.29 MIT/1.63。archive/source hashはresearch-dependencies.json。Rust1.100で隔離manifestをresolve/buildしHTTP1実要求とbounded clientを確認した。product Cargo/lockはまだ変更していない。

/tmp/soda-native-http-probe-02899s2iのprobeでHTTP1 headers/timer/Axum route/Reqwest chunkを実通信。別probeはIO wrapperのDrop観測で、HTTP upgrade Future完了後もWSがIO所有を保持し、socket終了時に解放することを確認した。初回はkeep_alive(false)がUpgradeヘッダーを落としてMissingConnectionUpgradeHeaderとなった。keep_alive(true)で成功。designではordinary responseにConnection: close、101には付けない形を選び、WSを壊さず通常HTTPのidle接続を残さない。これは調査prototypeの失敗でproduct回帰ではない。両rawを保持し、成功したupgrade probe source/manifest/lockをresearch/へ写した。

## 実装アンカー / 境界
A1–A4の現行library/CLI、new server/runtime/{storage,lifecycle,http,ws,transport}.rs/bin/soda.rs（名称はdesignで確定）、sodactl client module、domain Serialize、scripts/smokeとnew実process smoke、server/client docs。元repo/固定参照/live credentialを変更しない。testsはtemp/port0、追加network依存は必要featureのみexact pin、current native APIは旧285methodの形をadapterで再現しない。

## designへの申し送り
state-dir/process lease→bounded typed reads（全既存状態を検証）→missing通常初期化→bind/認証準備→ready。失敗でreadyを出さない。AuthStorageのworkerはprocess leaseを所有し、IO不明/失敗はsticky faultでserverを止める。HTTP pending request drop後もaccepted auth処理をactorが完了し、shutdownはadmission fence→接続/upgrade guard回収→auth Shutdown/IO settlement→lease解放。pool/connection/WS/入力/期限の数値とHost/Origin/cookie/CLI/APIをdesignで固定する。SIGTERM/crash/通常再起動/不正非上書き/WS失効の実試験を用意する。初回tokenは一度だけ明示出力、紛失時はoffline管理更新を同じstate lease下で実行し、稼働中の所有を横取りしない。TLS/PTY/Vue/他OS/正式性能の親後続を明記する。
