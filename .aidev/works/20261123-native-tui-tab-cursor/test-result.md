# 検証 · Linux TUIの選択ペインのカーソル

実Rustサーバーと通常の管理WSを使い、二つの内側PTYと実外側PTYを接続した。外側PTYのANSIを再現し、選択先の本文の直後にカーソルがあることを直接観測した。

- AC1。初期フォーカスから別のペインへの前進、別ペインが後から出力したときの位置の維持、外側の132×43から108×35へのリサイズを確認した。座標を、画面で観測した本文の行と列で照合した。
- AC2。内側を非表示にした場合、内側で可視でも枠の右端より外にある場合を確かめた。実端末からカーソルモード不明を返すと実カーソルの設定を変えず、選択先のそのセルだけが反転した。選択を変えると前のセルが元の状態になった。
- AC3。読み取り専用の画面に操作カーソルと反転はなかった。操作中の既知・不明両モードで外側の画面・端末属性・シェル入力を復元した。

## 失敗対照

固定候補 `5197fbde` は同じ実PTYの本文を描画しても、選択したペインの最初のカーソルが見えなかった。

```text
AssertionError: outer cursor stayed hidden at P0200
```

修正後の配布ビルドで同じ実試験が合格した。

```text
ok real active cursor followed selection and resize, survived background updates, and hid out of bounds
ok unknown outer mode inverted only the selected cell without claiming the cursor; read-only stayed clear
```
