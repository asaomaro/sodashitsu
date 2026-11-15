# レビューガイド: 製品拡張ランタイム

## 読み順
1. `runtime/extensions.rs::Host::start/own` と `storage.rs::StateFiles::directory`: 同じprivate state directory/leaseの下で既存controllerを起動する。NoServicesだけを使い、画面権限やHTTP secretを子へ生成しない。
2. `http.rs::{extensions,extension_operation}` → `Host::call` → `extensions.rs::run`: Host/Origin/body/JSON認証、8件queue、dequeue時secret再検査。Logはsnapshot publishを行わない（D9）。domain watchと明示管理操作だけがpublishする。
3. `extensions.rs::{settle,Guard,drain}` と `transport.rs::run`: accepted管理futureを取消しない。停止通知時は先にstop_nowして同じfutureを完走。Guardは異常時のcleanup bundleを独立taskへmove。transportの10秒はjoin待機期限だけで、owner/IO/leaseを捨てない。
4. `extension_runtime.rs` と `extension_runtime/peers.rs`: HTTP/失効/現在schema診断、実Rust/Node、scope、log上限・読取副作用、再起動取消、登録追加/変更/削除とreap。明示test-support/envは`smoke --extensions`が用意する。

```mermaid
flowchart TD
  API[認証HTTP] --> Queue[8件queue]
  Queue --> Check[実行前の再認証]
  Check --> Owner[管理futureのowner]
  Domain[accepted domain watch] --> Snapshot[UUID/pane snapshot]
  Snapshot --> Host[既存Controller / Authority]
  Owner --> Host
  Host --> Child[Rust / Node実プロセス]
  Stop[Clients.stop/fault] --> Revoke[stop_now / 管理future完走]
  Revoke --> Drain[group回収 / IO実完了]
  Drain --> Lease[最後にstate lease解放]
```

## 証跡と限界
- 5箇所のfix-only負対照は`negative-t1.py` / `negative-t3.py`と各negative/positive原ログ。旧形式への互換コードではなく現在OS/認証/IO所有の検証。
- 個別taskcheck、crossとfresh finalの記録はreview.md/metrics.yml。最終root検証とcommitted外部worktree18入口smokeはtest-result.md/原ログを参照。
- これは親T7の起動/観測slice。設定編集/承認UI/配布/業務サービスとVueの拡張管理UIは残る。正式性能・他OS・全移植完了を主張しない。別プロセスはOS sandboxではない。
