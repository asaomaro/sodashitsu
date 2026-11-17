# レビューガイド: プロジェクト成果物の配信

## 目的と責務
大きい成果物を拡張のNDJSON本文へ載せず、現在のアプリ／ビューと明示projectに結び付く単一ファイルとして表示する。新規利用者向けcurrent契約だけを実装し、初回移行／旧stamp readerは持たない。差分は61製品ファイルに及び、FS／認可／HTTP／SDK／表示を跨ぐためこのガイドを添える。

```mermaid
flowchart LR
  SDK[Rust / Node SDK] --> Ports[actual ScreenPorts]
  Ports --> Guard[Authority → Source → script設定]
  Guard --> Broker[予約と短命参照]
  Broker --> IO[Core owned IO / pinned FD]
  HTTP[GET / HEAD] --> Broker
  Broker --> Frame[opaque成果物 / served Vue]
  Stop[失効と停止] --> Broker
  Stop --> IO
```

## 読む場所
- [targets.rs](/workspaces/sodashiitsu-rust/crates/server/src/runtime/artifacts/targets.rs:16): actual current guardとSource ownership世代／script version。project／設定を往復しても古い参照を復活させない。
- [open.rs](/workspaces/sodashiitsu-rust/crates/server/src/runtime/artifacts/open.rs:83): quotaを予約し、IO後に同targetを確認してpendingをentryへ原子的に移す。返信取消で新たに公開しない。
- [body.rs](/workspaces/sodashiitsu-rust/crates/server/src/runtime/artifacts/body.rs:95): GET／HEAD共通の非同期stat後再検査、各chunk後のcurrent確認。BodyLeaseはFDを所有しない。
- [owner.rs](/workspaces/sodashiitsu-rust/crates/server/src/runtime/artifacts/owner.rs:63): started IOをjoinするまでStateFiles leaseを保持する。timeoutを実IOの終了とは呼ばない。
- [Rust API](/workspaces/sodashiitsu-rust/crates/extension-sdk/src/artifact.rs:42)／[Node API](/workspaces/sodashiitsu-rust/packages/extension-sdk/src/artifact.mjs:33): exact整数stampと秘密参照型、結果不明の自動再送無し。
- [実ブラウザ結合](/workspaces/sodashiitsu-rust/web/tests/artifacts-integration.spec.ts:31): 実runと現在grant、main/view、5MiB、失効、通常通信制限と入力所有。close後の状態はHEADで確認し、正常なGET中断を失敗と混同しない。

## 境界と検証
参照は15分のbearerで、知っている者が直接読める。CSPは通常HTTP／WS／frame／DOMを制限するが、WebRTCを含む全通信遮断やOS sandboxは保証しない。既知URLへの同じframe自身のnavigationも可能。ファイルはimmutable snapshotではなく、送信済みbyteを取り消せない。

Core36／server201／SDK-browser215の子証跡、37単一保護負対照とexact復元、全子review後のcommitted独立targetで実両SDK結合2件を受入。件数を単純に足さず、[親test-result](test-result.md)の12AC対応と各子の未結合穴を確認する。他OS／正式PSS等と上位残機能は未受入。
