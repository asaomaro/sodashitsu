# 検証 · Linux端末表示の再接続

Sodashitsuの実サーバー、ペイン内と外側の実PTY、通常管理WSを中継する実TCP接続を使った。試験用の状態ディレクトリとプロジェクトを毎回作成した。

- AC1。閲覧・入力中に、中継の管理WSだけを切った。外側PTYから再接続の見出しと本文の消去を読み取った。別の管理WSで同じペインとrunを購読した。入力モードでは復帰前の最初の照会を切り、二回目の接続で復帰した。
- AC2。新しい投影への確定要求を中継で保留し、本文が出ずACKも無いことを観測した。待機中に打ったキーはペインと管理WSの両方に届かなかった。解除後に新しい画面と対象を照合した。入力モードでは待機後に新しく打った文字列だけが実PTYに届き、閲覧では通常キーを送信しなかった。
- AC3。同じ認証への再接続待ち中にログアウトすると、終了コード3と認証の診断を返した。直前のrunを停止して同じペインに別runを起動すると、別runを購読せず対象が利用できない旨を返した。待機中の終了、複数回のTCP切断による再接続期限、初回投影確認の期限を各ケースで発生させた。外側の画面と端末の属性、終了後のシェルへの実入力を確認した。

## 終了前の貼り付けの失敗対照

最初の固定候補 `069bef15` は実PTYと既存TUIの起動確認6本を通過した。追加点検で、端末からの貼り付けの終端が未着でバイトがまだキューにない場合を空き状態と判定することを確認した。別作業ツリーで貼り付け途中の条件だけを外し、同じ単体試験を実行した。試験後に対象ファイルを復元し、`cmp` ときれいな作業ツリーを確認した。

```text
$ cargo test --locked --quiet -p sodashitsu-tui --lib interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input -- --exact
interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input --- FAILED
assertion failed: !input.input_idle()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 48 filtered out; finished in 0.00s
```
