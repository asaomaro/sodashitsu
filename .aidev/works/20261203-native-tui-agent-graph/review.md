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
