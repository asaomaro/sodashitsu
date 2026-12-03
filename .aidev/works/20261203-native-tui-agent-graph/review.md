# レビュー記録

## 上流の独立点検

### requirements R1 — Terra medium

```text
CHECK: findings
FINDINGS: 2
- [should] AC-I1/I3にグラフを閉じる具体操作が足りない。選択解除後のEscと通常画面への復帰を明記する。[conv:-]
- [should] ABS指定起動、実行回数、fork由来と編集可能線の区別がscopeにあるがACで検証されない。観測可能な基準へ含める。[conv:-]
```

Solへ要件差分のみ修正を引き継ぐ。

### requirements R2 — Terra medium

```text
CHECK: ok
FINDINGS: 0
```

R1の閉じるキー・状態ディレクトリ・回数とfork線の区別を修正。内部一貫性を点検し、一次参照の照合はrootのprimary-notesに分けている。

### design R1 — Terra medium

```text
CHECK: ok
FINDINGS: 0
```

内部点検と別にrootの一次設計点検で、supervisorを追加要求に含めて受理する一方、その段階がclientの後送に依存している点を修正対象とした。フォームを閉じた後も受理済みの一連の効果を所有する境界をサーバーの既存jobへ揃え、active処理の有限上限と新要求の型/bytesも明記してR2で点検する。

### design R2 — Terra medium

```text
CHECK: findings
FINDINGS: 1
- [should] 20秒期限または資格失効が作成後・起動前、または起動後・監督保存前に生じた場合のphase/reason/continueを定義し、確実な未適用と不明・既知locationを区別する。[conv:-]
```

内容を変えず固定返却形式だけを再提出させてからreportした。上限2回のため3回目のdoccheckを重ねない。Solに最小の状態表を補わせ、rootが契約とsourceを再確認し、同じ契約をarchitectureの責務と状態表・独立点検に引き継ぐ。残る疑問はdecisionsと最終reviewにも残す。

### architecture R1 — fresh Terra medium

```text
CHECK: ok
FINDINGS: 0
```

サーバー追加ジョブの期限・資格失効の状態表と既知location/継続の責務をarchitectureへ明記し、design R2からの確認事項を引き継いだ。親管理WSと一つの窓の所有、通常の入力復帰と外側TTYを重ねない構造を独立点検。引用先のsourceはrootが直接確認した。

### tasks R1 — fresh Terra medium

```text
CHECK: ok
FINDINGS: 0
```

4タスクの依存・対象・12AC対応と検証分担の内部一貫性を確認。rootも実物の関数・再利用fixtureの存在を確認し、coverage strictの12/12・gap0を確認した。
