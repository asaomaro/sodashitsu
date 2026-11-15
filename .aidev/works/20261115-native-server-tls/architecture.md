# 構造: native TLS transport

## アーキテクチャ概要
```mermaid
flowchart LR
 Config --> TLS[tls prepare / bounded file IO]
 TLS --> State[current state/auth/lease]
 State --> Accept[TCP SocketIo / permit64]
 Accept --> Handshake[TLS handshake / permit8 / 5s / stop]
 Handshake --> HTTP[generic HTTP1 / Host-Origin / Secure]
 Accept --> Plain[plain loopback]
 Plain --> HTTP
 HTTP --> WS[WS guard / upgrade retains IO]
```
## コンポーネント / interface
- runtime/tls.rs: public TlsConfig（pathのみ、key内容なし）、validate_hosts、PreparedTls(TlsAcceptor/hosts)、async prepare。有限OperationPool/BoundedFile/Outcomeはこのstartup readonly仕事で所有。key rawはZeroizing<Vec<u8>>で失敗時も消去。
- runtime/mod.rs: Config.tls:Option<TlsConfig>、prepareをstate前にawait、bind後にAccess{authorities,origins,secure,primary}生成してSharedへ。domain/auth/leaseは従来所有。
- transport.rs: SocketIoはTCPpermitの唯一owner。TLS担当関数が8枠をtry取得し、stop/5s/acceptをselect。完了してhandshakepermitをDrop後、generic connection<T:AsyncRead+AsyncWrite+Unpin+Send+'static>へ。Box TLSでlargevariant回避。HTTP/WSは同一router。
- http.rs: public primaryURL/集合、scheme、set/clear Secureだけを更新。認証/UUID/schema/失効は変更不要。
- soda.rs: currentCLIからConfigを直接構築、未指定TLSはNone、新Config producersも直接更新。互換constructorなし。
- sodactl/client.rs: endpointはcurrent URL/optional CA、CLI単一用途processでring provider installを成功確認してreqwest builderへ。CAは有限regular同FD read、only trust指定、通常はOS verifier。既存proxy/redirect/budget継続。

## 所有 / 停止シーケンス
acceptpermit→SocketIo→TLSstream→HTTPupgrade→WSまでTCP枠を保持。handshake専用枠はhandshakeFutureの同一scopeで所有し、失敗/drop/stopで解放。managerのstop→JoinSetdrain→Clientsdrain→authShutdown+join→IOsettle→全permit返却の順序を保持。TLS素材IOにはstate mutationもleaseもなく、worker自身のpoolpermit/FDをcancelで放棄しない。

## 設計判断
explicit hosts/現在のAPIを採り自動bind名追加/旧Node TLS readerを作らない。serverはexplicitrustls builder、CLIは単一用途processでexplicitring install（reqwest通常OS verifier APIを維持し不要なplatform verifier直接依存を増やさない）。PEMはrustls reexport。TLS1.2は通常標準として提供、旧application互換ではない。初回tokenはcurrent新規初期化の通常機能。

## tasksへの申し送り
T1 library TLS/HTTP/currentConfig producers+重要検証→T2 soda/CLI/CA+実process+重要検証→T3 release TLS production smoke/docs。T1/T2のみtaskcheck、T3はcrossへ。全体cross/fresh final、外部committed15smokeとlocalcommit。設定readerの段階bridgeは作らない。
