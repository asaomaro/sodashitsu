# テスト結果 · ペイン内CLIのWebプレビュー起動

## 検証条件

Linuxの隔離環境でSodashitsu A・Bと各配布CLIを起動する。Aの通常管理WSと、Aを通るBのTerminalClientを別の実Chromiumページから操作する。Bへの経路には実OpenSSHを使う。実PTYの `sodactl preview open` の標準出力と終了結果を、実際のブラウザーWS・レスポンス・DOMと突き合わせる。物理応答の保留だけ、同じRustサーバーを特定の送出点で止める試験用バックエンドを使う。

## 受け入れ基準

- AC1。現行ペインの候補と表示許可の省略、完全UUID、一意な先頭部分を実CLIで通す。ペイン外・他ペイン、候補や表示許可のなし・複数、停止済み候補、未接続の表示許可を拒否する。拒否された依頼のブラウザーofferと上流通信は生じない。ペイン外は終了1、引数不正は終了2。実Unixソケットで16件の待機中に短い一覧が通り、17件目が予約前に拒否され、1接続を閉じた後に同じサーバーで枠が戻る。
- AC2。AとBのChromiumで認可204、現行のHTML 200とDOM、同じ管理WS・同じ依頼の `read:true` と受理を順に観測し、実CLIの成功JSONの依頼UUIDと一致する。非選択中は読取り完了後もCLIを保留し、表示し直すと同じ依頼が続く。502の現行iframeと、成功した別iframeのUUIDを実Bの応答で区別した。本文途中の切断も現在の受理に使わない。
- AC3。ブラウザーのブートストラップを保留した状態のCLI取消は、新しい上流を作らずiframeを回収した。Bの実上流を保留した状態とし、CLI取消・候補世代差替え・実SSH切断を別々に実行した。どの場合も元のソケットのEOFとiframeの回収を観測した。受理の後にCLIの物理返信を止めて元CLIを終了させても、そのBの上流アプリWSは同じソケットのままエコーを返す。Bの物理切断後もAの上流WS・通常管理WS・PTYを使える。成功返信の一部を書いた後に表示を閉じると、残りの成功JSONは流れない。CLIは同じ相関を欠く応答・部分返信・EOFを `outcome_unknown` として再送しない。
- AC4。配布CLIとVueの結合手順は `./scripts/smoke --preview-pane-open`、操作手順は [sodactl](../../../docs/sodactl.md)。書式・型検査、プロトコル、CLI、サーバーのプレビュー・資産・機器WSを起動確認に含める。

## 回帰試験

[独立点検の記録](review.md)に、受理の競合・期限と送受信・非表示切替での実送信の負対照を記載した。

読み取りループと物理送信の表示条件を外した配布資産で、それぞれ実Chromium試験が失敗した。

```text
AssertionError: {'operation': 'vueHiddenRead', 'type': 'AssertionError', 'trace': []}
```

開きかけのiframeを一覧照合から外した配布資産で、それぞれ実Chromium試験が失敗した。

```text
AssertionError: {'operation': 'vuePendingRemoved', 'type': 'TimeoutError', 'trace': []}
```
