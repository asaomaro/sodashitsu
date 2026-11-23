# 検証 · 現在のローカル承認へ返答する

固定製品コミット `008483316df428c23392b901a23944566a27a091`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の既存の設定、現在の端末、待機・監督への通知を参照した。

- AC1。配布Linuxで2つの実PTYを起動し、前面をエージェントとして認識できる試験用プログラムに実際の端末入出力を渡した。Codexの待機・承認待ちの描画で、通知のみと委任で届く本文とEnterを確認した。Grokの承認待ちを使い、一バイトで確定や取消を判定できない画面では人向けの案内が届くことを確認した。実Chromiumで設定の初期値、説明、選択した設定を開き直したときの状態、配送履歴と上限停止、通常の人向け通知を観測した。標準の履歴には返答IDを載せなかった。
- AC2。配布CLIの承認は元の実PTYに `0x0d`、取消は `0x1b` が一回届いた。別ペイン、受取側のrun再起動、古いペイン資格を新しいrunに載せた場合、同じrunの前面交代、適用後の再送、全体停止、61秒後に書込み0バイトを確認した。正常な受取側では管理セッションのログアウト後も専用返答が使えた。管理資格無しと不正な管理資格での一般キー送信は拒否され、入力0バイトだった。
- AC3。実PTYで返答を同時に二件送り、一件だけが書き込まれた。案内の本文のみ、完全に書き込んだものの受領結果が不明、開始前に取消の各状態で資格の登録を抑えた。元の画面が変わる出力をカーネルに残した場合と、所有者のキューへの受理後にソケットを閉じた場合を別々に確認した。どちらも受理済みの依頼の追加書込みは0バイトだった。配布版で物理入力の後に応答を読み取らず切断し、同じ依頼を繰り返しても元のPTYの受信が一バイトのままになることを確認した。制御ソケットでは正しい一バイト、未書込み、不明、不正な応答と認証を検査した。

## 負の対照

完全な案内の書込みを確定する条件を一時的に外すと、受領結果不明で登録を抑える試験が終了101になった。実書込みで未読出力を確認する条件を一時的に外すと、別のカーソルモードをカーネルへ書いた試験が終了101になった。変更した二ファイルを復元し、元ファイルとバイト単位で照合して固定コミットから再ビルドした。

```text
assertion `left == right` failed
  left: Some(95b6e411-056a-4087-8617-a4550f0ec00d)
 right: None

assertion `left == right` failed
  left: Written(4)
 right: Unwritten
```

## 外部作業ツリーの検証

固定外部ツリーから `aidev smoke` を実行した。Vueのビルド後にコミット済み配布ファイルとの差分が0であることを確認した。Chromiumの起動時にサーバーの実配信アセットとのバイト一致も確認した。外部ツリーのNode依存は同じロックファイルの既存インストールを使った。pnpmはそのシンボリックリンクを自動インストールの対象にできないという警告を出し、既存依存でビルドと試験を実行した。サーバー・CLIの配布版は通常のreleaseプロファイル、サーバー単体試験のバイナリはデバッグ情報生成を無効にしてリンクした。

Rust462件、Vitest637件、実Chromium21件が通過した。配布CLIの制御ソケットと引数・入口の9シナリオ、実サーバーとPTYの8シナリオが通過した。合計1137件。負の対照は件数に含めていない。

配布ファイルのSHA-256は `soda` が `d8356f92fb6dddba9c78446f15314eb395304b86852206317895cfca5bd6513f`、`sodactl` が `c687dfe5c913e3a98c11d8f0b904b4b6779b8be884111cbffd52b70d6375f36b`。

```text
ok controlled local CLI: exact one-byte reply, auth, malformed and lost result, no replay
ok shipped approval reply: approve
ok shipped approval reply: cancel
ok shipped approval reply: notify
ok shipped approval reply: unsupported
ok shipped approval reply: paused
ok shipped approval reply: new-run
ok shipped approval reply: lost
ok shipped approval reply: expiry, one-shot bound to the physical recipient
```
