# 構造 — Vueの接続先担当依頼

- `Client` と厳密な応答型が、Aの通常接続から一覧・承認・照会を送る。 `MachineTransport` は、表示中のBのワークスペースに引き続き使う。
- 依頼の一覧・受付の表示は遠隔ワークスペースに付く。処理の受付と対象を固定する状態は画面単位で持ち、切断や画面移動で旧画面の結果を適用しない。
- `App` は選択中の対象とAの監視を持つ。Aのペインを開く操作は、既存の選択確認と `WorkspaceSession` のペイン移動へ渡す。

```mermaid
flowchart LR
  Remote['遠隔ワークスペース'] --> Panel['担当依頼の一覧と操作']
  Panel --> AClient['操作元の通常Client']
  AClient --> ServerA['Aの一覧・承認・照会']
  Remote --> Bridge['Bを表示する既存の中継']
  Panel --> Guard['既存の移動確認'] --> Current['Aのペイン']
```

続きの指示や接続先を操作する権限は、担当起動の状態を扱うVue部品からは発行しない。
