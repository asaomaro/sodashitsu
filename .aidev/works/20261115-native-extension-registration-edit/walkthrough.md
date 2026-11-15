# レビューガイド: 登録保存から認証APIまで

## 変更概要 / 目的
新規利用者が現在の拡張登録を追加・更新・削除するbackend。01-storeがcurrent文書の安全な保存を、02-apiが実画面の権限・既知workspace・処理結果へ結線する。Vue編集フォームは後続。

## 重要ポイント
- SourceVersionはscope/場所/identity/raw fileを含み、自分のlock/tempが変えるdirectory時刻を除く。初回.sodaはprivate FDを保ったままno-replace publishし、新規fileもCreateOnly。
- project targetはRegistryの同じfenceで捕捉し、admission直前にepoch/folder/rootを照合。accepted IOは捕捉rootへ固定。
- 実同session WS grantをHTTP本文前・queue後・effect ownerで検査。管理機能をNDJSON peerへ渡さない。
- bounded journalはEntryを保持せず、既存WriteTicketの完了時刻とeffect/cleanupを参照。応答喪失やcloseはaccepted仕事を失わせず、未知を未実行とみなさない。
- HTTP body128KiBは明示POST editだけ。native raw JSON重複/depth/nodes/current Entry制約をtyped変換前に検査。旧controlsのstrict10fieldは変更しない。
- stop時はpane/extensions/authのcleanup結果を取得した後、実TCP/handshake permitの返却も待つ。error伝播より前に待ち、state leaseを実回収まで保持。

## 処理フロー
```mermaid
flowchart LR
 HTTP[認証HTTP / 実WS grant] --> Host[queue8 / journal32]
 Host --> Registry[同fence target + write予約]
 Registry --> Store[current Doc / SourceVersion]
 Store --> Pool[既存pool / commit / lease]
 Pool --> Ticket[既存WriteTicket / completed_at]
 Ticket --> Journal[bounded結果]
 Journal --> HTTP
```

## 主要な変更箇所
`crates/extension-host/src/store/edit.rs`、`crates/persist/src/file.rs`、`crates/persist/src/atomic.rs`、`crates/extension-host/src/controller/registration.rs`、`crates/server/src/runtime/extensions/registration.rs`、`crates/server/src/runtime/extensions/journal.rs`、`crates/server/src/runtime/http/registrations.rs`、`crates/server/src/runtime/transport.rs`。
子別の詳細は01-store/02-api walkthroughとtest-resultを参照。基点27ece2cからのfamily差分、8ACと子境界を照合する。

## リスク / 制限
GNU Linux、協調writer、有限journalの保証範囲。ファイル保存失敗でも対象runが一時停止/再起動する場合がある。新digestを自動承認しない。正式性能/他OS/残UIは受入範囲外としてnative親へ残す。
