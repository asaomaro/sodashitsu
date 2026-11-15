# 設計: native端末の継続配信と再接続

## アーキテクチャ概要
```mermaid
flowchart LR
 PTY --> Owner[PTY owner + native parser]
 Owner --> Cache[Lazy RenderCache]
 Cache --> Watch[Latest immutable snapshot]
 Watch --> WS[Authenticated WS transaction sender]
 WS --> Adapter[Current Vue/TUI adapter 後続]
 Input[HTTP input + connection/run] --> Hub[Accepted job hub]
 Hub --> Owner
```
解析はOwnerだけ。描画cache/transportの失敗でPTYや保存を巻き戻さない。render current observationは旧format変換ではない。

## コンポーネント / モジュール
- owned Row: 内部id/revisionを持つ。new/default/from_vec/cloneは新id、全mutable参照前にrevision更新、overflowは新idへ。swap/rotationではidごと移動する。Cell16byteは維持。値のPartialEq/serdeにはstampを含めない。
- terminal render: semantic型/compact row/RenderBudget/RenderCache。budgetはrow Arcの最終dropまでchargeを保つ。古いsnapshotが残ってもglobal allocation枠を解放しない。cacheはcapture時の現行両buffer行だけ。非購読時破棄。
- pane owner: 既存PTY/query/stop所有に描画watchを追加。初回captureとwatch登録はControl内で原子的。30fps timerで変更状態をpublish、syncは既存deadline。snapshot sequenceとrunを実行所有者に固定。
- Hub: 接続/認証/run fence、domain保存後watch更新、start/stop/終了の現在state。購読用replyはtyped channelとしてValueの通常操作replyと区別。accepted mutation jobはcaller切断で失わない。
- WS sender: 最大8購読、watch最新1値。送信は一transactionずつ、途中取消では未commitを廃棄してclose。変更row集合と現在行順で再構成する。clientはcommitした行辞書だけ保持し参照外を捨てる。
- Clients: connection UUIDをlease有効期間だけ公開し、同session grantと照合。取り消し前にacceptedされた操作は既存のaccepted intent原則に従って完了し、古い新規/queue未開始操作は再確認で拒否。

## インターフェース / データモデル
詳細の正典はdesign「インターフェース / データ構造」。snapshotにはnormal/alternate rows/cursor/history、mode、palette/cursor style、metadata。rowは文字列1本とcolumn layout、semantic style/link spans。内部opaque row tokenとrun内decimal sequenceをwireに用いる。global128MiB/per-pane16MiBのcopied row payload制限はallocator RSSの主張ではない。metadata/order/key/containerはnative bounded dimensionsとrow数で別途有限。

## 処理フロー / シーケンス
1. WS認証→ClientLease登録/welcome connection UUID。
2. current state/run照会→pane_subscribeをHubへ→ownerが初回snapshotとwatchを同時作成。
3. senderがbegin/row pages/commit。PTYは送信を待たずparserを進める。更新をwatch最新stateとしてcoalesceし、送信後に最新stateから差分を作る。
4. HTTP input/resize/stopはsame grant/connection/runをqueue admissionと実行前に検証。ownerは同一runだけのcontrolを受理する。
5. 切断/失効はlease無効化と送信停止。PTYは継続。再接続は新snapshot。exit/resize/domain更新はcommit済current stateから送る。
6. globalstopはtransport→Hub accepted jobs/PTY→auth/IO settlementの既存順序。描画budget超過はobserver通知/終了だけでPTYを停止しない。

## 設計判断
research F2の実測がvisible ANSI再解析を退ける根拠。parser全体の汎用serde化は不要でprivate execution stateをwireに固定しない。全raw replay journalは使わない。lazy row stamp cacheにより毎tick全history cellをString化しない。JSONは現行WSの直接拡張、binary diagnostic frameへlegacy aliasを足さない。

## tasksへの申し送り
T1 compact render/cacheとowned Row mutation検証、T2 owner/Hub/WS/current fenceとproducer更新、T3実通信/release/docs。T1/T2は状態/プロトコル重要点検、T3はcross。差分は段階的local commit、全体fresh finalとcommitted外部smoke必須。subtask層は不要で通常tasksを使う。画像/Vue/正式OS性能は親後続のまま。
