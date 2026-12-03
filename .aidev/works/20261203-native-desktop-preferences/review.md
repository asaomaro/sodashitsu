# レビュー記録: ネイティブの外見とCORE音声設定

## 上流文書の独立点検

### requirements R1 — 独立Terra medium

```text
CHECK: ok
FINDINGS: 0
```

### design R1 — 独立Terra medium

全12 ACの入力、全設定CASと草稿世代、音声一子所有と次回適用の内部整合を点検。rootは研究の一次資料と既存CLI/子群回収の実装を照合した。

```text
CHECK: ok
FINDINGS: 0
```

rootはD3の文言を明確化したため、R2で差分の内部整合を確認する。

### requirements R2 — 文言の独立再確認

通信を起こさない対象を管理サーバーと担当操作に揃え、既存Python IPCと矛盾しないことを文書内部で確認。AC/スコープは不変。

```text
CHECK: ok
FINDINGS: 0
```

### architecture R1 — 独立Terra medium

データ定義、保存・音声・GTKの境界と閉鎖シーケンスの内部整合を点検。

```text
CHECK: ok
FINDINGS: 0
```

### tasks R1 — 独立Terra medium

4タスクの対象・依存・完了責務の内部整合を点検。rootのstrict coverageは全12基準対応、gaps 0。

```text
CHECK: ok
FINDINGS: 0
```

## タスク点検ログ

### T1 R1 — 独立Terra medium

設定ストア全体CAS、既存URL画面の他項目保持、静的・連動の起動値解決を点検。root検出の新テストE0716は独立指摘に重複計上しない。実装本体は点検後不変更。

```text
CHECK: ok
FINDINGS: 0
```

### T2 R1 — 独立Terra medium

```text
CHECK: findings
FINDINGS: 1
- [must] 終了直後のClosedや次処理のRunningがwatchのFinishedを上書きし、id・世代・結果を消費できない。 — 根拠: settings_voice.rs::run [conv:-]
```

終了結果の保持と受領確認が必要。rootは修正前の指摘を記録し、実行中の入力固定検証が終了した後に修正する。

### T2 R2 — 終了receipt保持の独立再確認

R1の指摘を、receiptとACKまでの所有保持、閉鎖後の最後の結果の保持で修正。watch参照を解放してからOwnerを操作する契約も明記した。

```text
CHECK: ok
FINDINGS: 0
```

### T3 R1 — 独立Terra medium

```text
CHECK: findings
FINDINGS: 1
- [should] URL等の音声と無関係な草稿だけを取り消しても音声が失効する。 — 根拠: settings_window.rs::Ui::cancel [conv:-]
```

rootは指摘を受理。音声の編集項目が実際に変わるときだけ失効する修正と、通常GTKの制御した一覧取得中に取り消す負対照を準備する。

### T3 R2 — 音声と無関係な取消の独立再確認

Draftの実音声条件差分がある場合だけ失効するよう修正し、URLの取消と話者の取消の実値を確認するテストを追加。

```text
CHECK: ok
FINDINGS: 0
```

### cross R1 — 独立Terra medium

全4タスクの差分について、設定全体CASと起動時解決、CLIの項目別優先と音声プロファイル/話者の組、話者契約、終了receipt/ACKとGTK側の受領、世代失効と保存・音声の独立所有、通常smokeの結線を横断点検した。外部原典の照合はrootが担当し、委譲先は内部一貫性だけを見る。

```text
CHECK: ok
FINDINGS: 0
```

正式なコミット済み外部worktree smokeとfresh全差分最終レビューは後続工程に残る。

## 最終レビュー R1 — 初見の独立Terra medium

正式test承認後、実装とcrossを担当していない新規コンテキストへ、base `5dc1939c` から全4タスクと正式証拠を渡した。要件/価値/正確性/規約/保守性を点検し、全設定CAS、草稿世代、起動時解決、音声receipt/ACKと閉鎖、GTK操作、正式検証記録に具体的な指摘なし。

```text
CHECK: ok
FINDINGS: 0
```

must 0、should 0、nit 0。新規利用者向けの範囲と、Linux/CORE/私有ALSAによる検証の限界を保持する。テーマ・トレイ等を含む設定全体や他OSを受入済みにはしない。差分は保存・CLI/Python・GTKを跨ぎ、終了順と世代が非自明なので、確定コードのレビューガイドを作成する。
