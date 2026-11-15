# レビューガイド: current登録編集の認可HTTP

## 変更概要 / 目的
01-storeのcurrent単一Entry保存を、現在workspace・実画面接続・既存の保存チケットに結ぶ。ファイル全体のversionを確認し、任意pathをbodyから受けず、受理後の切断で仕事を失わない。Vue編集フォームやpackage/業務serviceは次の工程。

## 重要ポイント
- `controller/registration.rs`と`model.rs`: snapshot membership・folder・resolved rootを同じfenceで捕捉/再確認する。受理済みIOは捕捉rootに固定し、その後workspaceが移動しても書込先を変えない。
- `controller/actions.rs`: 既存の単一write slot/実settlement/completed_atを使う。Replace/Removeの対象だけを必要に応じisolateし、file effect noneをrun無影響と読み替えない。projectの新digestは自動承認しない。
- `runtime/extensions.rs`と`extensions/{registration,journal}.rs`: queue permit→有界record予約→送信。実same-session grantをdequeue/effect ownerで検査。Entryはjobだけ、journalは1KiB以内のmetadataで、旧Controlのwireと新Registrationの結果照会domainを分ける。
- `http/registrations.rs`と共通admit: 明示POST editだけ本文前のauth/live grantで128KiB、受信後も再検査。raw native JSONをtyped wrapperの前に通し、nested duplicateを落とさない。read128KiB/record16KiB、他入口8KiBを維持する。
- `transport.rs`: release smokeで、client登録消失と実SocketIoの接続枠解放の間の競合を検出。drainは瞬間のカウンタで未完了を即断せず、TCP/TLS予算の返却を待ってから結果を返す。通常の10秒期限と独立cleanupの所有は維持する。

## 処理フロー
```mermaid
flowchart LR
  A[Cookie + Host/Origin] --> B[editだけ実WS grant / 128KiB]
  B --> C[raw JSON + current Entry/UUID検証]
  C --> D[queue8 + metadata journal32]
  D --> E[同session grant + same-fence target admission]
  E --> F[01-store / owned WriteTicket]
  F --> G[実保存からreconcile + scoped run停止]
  F --> H[同session・同domainの既知ID照会]
  H --> I[確定 / 拒否 / 取消 / 未知 + effect/cleanup]
```

## 確認範囲と限界
実Rust/Node、HTTP/WS、2project承認、原文競合、応答未読・画面close・保留IO期限・foreign lock・停止/lease再利用を試験。各重要task/crossとfix-only再build負対照の記録はreview/test-resultへ。子scope外の全18smoke・既存Vue40・8AC最終結合は親で閉じる。GNU Linux以外/正式PSSは未測定で、無協調same-OS-userの完全CASやfsync/OS sandboxは保証しない。read不可OS権限と非中断syscallの結合の範囲をtest-resultから落とさない。
