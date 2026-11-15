# 構造設計: topology intentの所有

## アーキテクチャ概要
既存層を維持し、純粋な変更候補と副作用所有者を分ける。境界は変わらないがprocess/保存失敗の状態遷移が複雑なため任意architectureを実施する。

```mermaid
sequenceDiagram
  participant H as HTTP handler
  participant A as Hub actor
  participant D as Native domain
  participant P as PTY owner
  participant S as StateFiles
  H->>A: authenticated Edit (queue)
  A->>D: plan(current, edit)
  D-->>A: validated Change
  A->>P: launch added / retire removed
  A->>S: save(expected, candidate)
  S-->>A: saved or error
  A->>A: publish only on success, reconcile slots
  A-->>H: outcome (caller may already be gone)
```

## コンポーネント / モジュール
- domain operations: 入力の構造、UUID生成、木/焦点/順序/名称編集、候補全体検証。IO/serverへ依存しない。
- Hub topology: domain Changeを実行。既存Stateのlaunch/publish/slotを利用、別actor/lockを増やさない。
- PTY owner: processとterminalを所有し、stop/finishで回収。domainはPIDを永続化しない。
- StateFiles: 既存の単一writer/CAS/atomic replaceを所有。
- HTTP: Cookie auth/Origin/Host/body予算の検査とEdit decode。accepted jobはHubが所有する。

## インターフェース / データモデル
Edit/Change/Outcomeはdesignのcurrent contract。Change.documentのみが検証済み状態で、added/removedは同一候補から導出。metadata変更時もslotのpane記録を候補に合わせる。schema1自身は変えない。

## 処理フロー / シーケンス
- preflight失敗: IOなし/旧domainとslot不変。
- add成功: plan→launch→save→publish→slot登録。launch失敗ではsaveなし。save失敗ではhandleをstop/finishし、回収不完了をfaultとして扱う。
- close成功: plan→全対象stop/retire→save→publish→slot除去。save失敗では旧domain/slotを残し、終了済という実際の状態を観測可能にする。保存workerは失敗時にfaultへ移るため、以後のmutationは拒否する。namespaceはshutdownまで保持し、通常再起動で安全な保存状態を読む。
- close回収失敗: stopは全対象へ先に送る。retireは全対象を試し、1件でも失敗したらsave/publish/slot除去へ進まずShutdownIncompleteでfault。旧domain/全slotを保持し、終了済み対象にはexit、未回収対象にはcleanup_incompleteを残す。fault後は新mutationを拒否しshutdownで全slotの回収を再試行する。
- metadata成功: plan→save→publish→slot metadata同期、PTYを再起動しない。
- caller disconnect: oneshot送信失敗でも実行済みjobは完了する。auth失効は従来通り実行開始時にも検査する。

## 設計判断
単一actorを継続するため同時編集が古い全stateで上書きされない。HTTP handlerにhandleを保持させる方式はcaller取消で所有を失うため採らない。削除は回収後に保存し、save失敗を端末が実行中という意味へ変換しない。独自transaction journalや旧Node変換は追加しない。

## tasksへの申し送り
T1純粋編集→T2 accepted副作用/API→T3実受入。T1/T2は重要taskcheck、crossで保存snapshot/slot/通知の同一性と取消を確認する。既存tasksの範囲・依存は変わらない。
