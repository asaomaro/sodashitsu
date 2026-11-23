# 検証 · ローカル監督役への配下一覧

固定製品コミット `b1e3ec8ae0c346299535f9bd9851594c17368948`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `SupervisorNotifier`、監督役ごとの集約と文面の処理を参照した。

- AC1。固定の時計を使い、配下の集合と2秒、停止、別の監督役が送れる場合の選択を確認した。配布版の実PTYで、二つの追加を一つにまとめ、承認待ちから入力可能になるまで送らなかった。同じペイン内で実行ファイルが交代しても、構成が同じ間は再送しなかった。通常再起動後、保存した同じ構成の線を読み取れて実PTYは0バイトだった。配下を変更すると現在の一件が届いた。
- AC2。配布CLIの現在構成と各線の履歴を実PTYの一つの本文とEnterに対応付けた。配下を差し替えると現行のIDを使い、同じrunに報告されたエージェント種別を一覧に含めた。全体停止中に普通の端末入力が届き、案内は待った。再開で確定内容を送り、上限1の設定のまま二度の構成変更が届いた。作業中・停止中の先行グループがある場合に、送れる別のグループを選んだ。
- AC3。実PTYで本文の後に全体を止め、Enterが届かず履歴は部分となった。別の試験で配下を差し替え、前の部分結果は残った元の線だけに付き、新しい線は次の配送まで空だった。0バイトの受領後に同じ案内が一つ届いた。通知全体を書き込んだあと受領結果を欠落させ、現行履歴は結果不明となり、約6秒の観測で追加入力がなかった。

## 負の対照

固定外部作業ツリーで、本文とEnterの物理書込みに使う現在のグループの判定を外したところ、停止後にEnterが届き、部分を期待した試験が失敗した。起動時の同一構成を通知済みと扱う条件を外した配布版では、通常再起動後に実PTYへ案内が届き、配布バイナリの試験が失敗した。変更を復元して各ファイルをバイト単位で照合し、固定コミットから再ビルドした。

```text
assertion `left == right` failed
  left: Null
 right: "partial"

AssertionError: restored supervision was delivered again
```

## 固定版のビルドと実行

外部の固定作業ツリーから `aidev smoke` を実行した。Rustはドメイン49件、グラフ配送7件、観測1件、通常管理WebSocket38件で計95件。配布soda・sodactlの実PTY試験2シナリオを含め、97件が通過した。サーバー単体試験はデバッグ情報生成を無効にしてリンクし、配布版は通常のreleaseプロファイルを使用した。

配布ファイルのSHA-256は `soda` が `8498d2c29bf5bd77ad7e01f3f83b1680d236810a8e967308c3d34df629509d92`、`sodactl` が `cafcfdeda3a5aba1b5c0517931a6d69b135712b0dd9fe9ead6be56beea912135`。

```text
ok supervision: real group, blocked wait, global pause, manual PTY input, history and unchanged limits
ok supervision: no restored prompt, then one current prompt after a new membership change
```
