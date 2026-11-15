# レビューガイド: 実画面からの拡張管理

拡張の現在状態・全登録・ログをVueから読み、有効/無効とproject承認/拒否/取り消しを実画面の権限で保存できる。HTTP応答を失っても、送信前に確保した操作UUIDから結果だけを照会する。Node版の引継ぎ/互換readerは追加しない。

```mermaid
flowchart LR
  Vue[Vue dialog] --> Client[typed Client / connection epoch]
  Client --> HTTP[authenticated HTTP]
  HTTP --> Grant[live same-session grant]
  Grant --> Host[Host queue + bounded journal]
  Host --> Core[Controller / expected digest]
  Core --> IO[owned write tracker / persist]
  IO --> Ticket[WriteTicket + completed_at]
  Ticket --> Host
  Host --> Result[read-only operation result]
  Result --> Client
```

## 点検の入口
- `crates/extension-host/src/controller/actions.rs`: 候補とexpected digestのsame-lock受理、既存write trackerが実完了時刻を最終通知前に設定。caller取消でIO所有を失わない。
- `crates/server/src/runtime/lifecycle.rs`と`extensions/control.rs`: 実native WS registryの同session grantをHTTP、dequeue、effect ownerで検査。NDJSONの管理methodはunsupportedのまま。
- `extensions/journal.rs`: queue permit後にawaitなしで32件journalを予約。queued/starting/ticketとpre-write拒否、same-session照会、確定後5分・古い確定結果evict。Starting異常はeffect unknown、進行中はevictしない。
- `web/src/extensions.ts`と`client.ts`: strict envelope、current Unicode scalar数、既定64KiBと管理だけの有限上限。mutationを自動再送せず、epoch更新後は既知UUIDのreadだけで確認。
- `components/ExtensionManager.vue`: closeで未送信確認/readだけ破棄し、accepted promise/UUIDを保持。logoutでunmount/private表示破棄。通常pollはmetadata、全本文は選択/明示更新だけ。focusは旧所有者・open generationと現在のDOMを確認して戻す。

## 動作と限界
サーバの実現在保存と通常restartは製品機能。結果journalは永続ではなく、evict/期限/サーバ再起動の404は未実行の証明にならない。未知結果を新規変更で無意識に置換せず、利用者が明示して現在状態を確認する。別processの任意コードを同一OSユーザーから隔離する仕組みではない。

reload/restartは既存の現在設定への明示操作。永続判断のexpected digestと結果journalはchangeに適用する。設定ファイル編集・package・業務service routing・残Vue/CLI/TUI/desktop/media・正式性能/他OSは親workへ残す。

## 証跡
[test-result.md](test-result.md)に全14AC、原ログ、8種類のfix-only負対照と厳密復元、タスク/cross点検をまとめる。外部18smokeはcommitted worktreeの独立targetで実行し、Vueをそこで再build、埋込app.js bytes照合、設定exact復元、worktree cleanをdriverで確認する。代表画像は[390px](extension-390.png)・[通常幅](extension-details.png)。fresh finalは別の新規contextで行う。
