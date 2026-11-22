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

## 外部起動確認

修正済み固定候補 `70f4e575` をクリーンな別作業ツリーからビルドした。Rust49件、実PTY再接続7シナリオ、既存の4機能の起動確認および整形確認をすべて通過した。既存の表示試験ではアイドル時のログアウト前に対象接続のACKを観測し、応答待ちの入力と投影の途中で切断したときは、従来どおり保留を捨てて終了することを確認した。

```text
$ ./scripts/smoke --tui-reconnect
ok view restored the same run with a confirmed paint and discarded old keystrokes
ok input restored the same run after a retry with a confirmed paint and discarded old keystrokes
ok quit restored the surrounding terminal with no available management connection
ok retry-timeout restored the surrounding terminal with no available management connection
ok a replacement projection timed out behind the real confirmation gate without drawing or ACK
ok reconnect did not renew revoked authentication
ok a moved run identity could not be substituted on reconnect
$ ./scripts/smoke --tui-terminal-view
$ ./scripts/smoke --tui-terminal-input
$ ./scripts/smoke --tui-pane-cycle
$ ./scripts/smoke --tui-clipboard-x11
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 6 本)
```

## 分割入力の失敗対照

最終レビューの指摘に合わせ、貼り付けの開始記号とUTF-8のバイト境界を追加した。別作業ツリーで新規に受理した未確定バイトを確認する条件だけを外すと、開始記号が途中まで届いた時点で失敗した。試験後に対象の3ファイルを戻し、`cmp` ときれいな作業ツリーを確認した。

```text
$ cargo test --locked --quiet -p sodashitsu-tui --lib input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input -- --exact
input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input --- FAILED
assertion failed: decoder.input_unfinished()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 49 filtered out; finished in 0.00s
```
