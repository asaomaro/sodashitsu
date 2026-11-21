# 検証 · 開発Webアプリのプレビュー候補

## T1 候補型と有界登録

入力の3件と所有状態の2件が通過した。実行先の管理port、同名置換、停止とその再試行、旧世代と別ペインの拒否、ペイン9件目とサーバー33件目の独立した拒否、容量の再利用を確認した。最大エンコードの各候補は772バイトで、8候補の一覧は末尾改行と固定枠を含めた8192バイトに収まる。

名前の空白について固定版と同じNodeのtrim、BOM、U+0085を調べた。旧処理の回帰試験はBOM付きの名前を正規化できず失敗した。修正後は同じ固定版の境界を受け入れた。

```text
assertion `left == right` failed
  left: Some(Name("\u{feff} Web \u{feff}"))
 right: Some(Name("Web"))

test result: ok. 3 passed; 0 failed; 0 ignored
test result: ok. 2 passed; 0 failed; 0 ignored
```
