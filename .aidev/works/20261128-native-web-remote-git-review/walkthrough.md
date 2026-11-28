# レビューガイド: 選択したSSH先のGit閲覧

## 変更概要と目的

Linuxの通常ログインWebで、選択先Bの現在のプロジェクトの履歴・変更・差分を読み、同じ有効な端末へ戻る。既存Git producerとOpenSSH mux、Vue dialogを接続した。Git書込み・遠隔TUI・他OSは対象外。

## 重要ポイントと主な箇所

- `crates/server/src/runtime/git_history/broker.rs:44`: Local/Bridge ownerを内部で区別。同runtime caller・現在のterminal actor・PJ世代を受理/採用で確認し、取消後も実子のsettledまで共有枠を持つ。
- `crates/server/src/runtime/http/machines/relay.rs:86`: 本人の物理pin、git-read-v1、固定四POSTと本文上限を確認する。
- `crates/server/src/runtime/machines/proxy.rs:399`: 未pollのOPENは取消後に発行しない。発行済みOPENの結果は引き取り、active streamはabort_unsent→drop→退役まで所有。Bは既存IOを使い、追加の監視は置かない（D8）。
- `web/src/machine-scope.ts:106` と `web/src/App.vue:383`: current bindingの能力を採用済みrebindで画面へ反映。初回の一時suspendでも既存クライアントを作れるよう初期能力を先に採取する（D11）。
- `web/src/components/WorkspaceSession.vue:402`: Git ownerのworkspace/PJ/pane/run/status/接続とfocusを確認する。同runだけ自動で端末へ戻し、利用者が後から選んだfocusを奪わない。

## 処理の流れ

```mermaid
flowchart LR
  W[Web: scopeと表示対象] --> A[A: pinと四POST]
  A --> B[B: actorとcallerとPJ]
  B --> G[既存Git producer]
  G --> B
  B --> A
  A --> V[Web: stateとstatus確認後に採用]
```

## 検証と限界

固定product commitは2c94f8b5。関連server138・wire11・Web725・DOM15、配布remote8/local12/既存machine1、TUI6を記録した。固定commitの別worktreeから実SSH起動2本も成功。集計916に再実行を重複加算していない。全serverの一括実行ではない。途中の製品退行と試験fixture不整合はtest-result.mdに分けて記録した。

B要求内とWebの観測したPJ変更は保護するが、両方の観測外でPJが往復する場合や要求間の同じパス実体の連続性は保証しない。保持した完成HTTP応答の破棄を実子回収の証拠と扱わない。詳細はdesign.md・decisions.md・test-result.mdを参照する。
