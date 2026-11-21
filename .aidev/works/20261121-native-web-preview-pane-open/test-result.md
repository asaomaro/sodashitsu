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

## 同一表示先の次の依頼での差し戻し

実Chromeで最初の依頼を受理し、アプリのWSでエコーを確認した。同じ許可を使う同じ実PTYから次の起動を依頼すると、2件目の上流HTTP接続は作られず、CLIは約25秒で終了1になった。最初のWSではその後もエコーを受けた。

```text
repeated CLI exit 1: {"error":{"message":"preview_not_found","name":"PaneInvocationError"}}
second same-pane CLI timed out with no second HTTP request while the existing browser app WS stayed live
```

新しい同一表示先のChromium試験を旧配布候補 `4d0a1059` のバイナリに対して実行すると、2件目の現在の受理が成立しない。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_web_preview_gateway.py", line 871, in <module>
    main(*(str(Path(arg).resolve(strict=True)) for arg in args), vue=vue, pane_open=pane_open)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_web_preview_gateway.py", line 778, in main
    pane_open_gateway(root, stack, cli, env, a_url, a_token, a_target, a_cli, a_app,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_web_preview_gateway.py", line 615, in pane_open_gateway
    second = accepted("a", a_cli, registered["id"])
             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_web_preview_gateway.py", line 570, in accepted
    read = through("vueReady", key=key)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_web_preview_gateway.py", line 200, in send
    assert observed.pop("ok"), observed
           ^^^^^^^^^^^^^^^^^^
AssertionError: {'operation': 'vueReady', 'type': 'AssertionError', 'trace': []}
```

修正後の実Chromeで1・2件目の依頼IDを各CLI成功に照合し、選択中のiframeが変わっても、元の2ソケットでエコーを確認した。3件目を認可前に取り消しても2つの上流が継続した。選択中の2件目を閉じるとその接続だけが閉じ、1件目が元のiframeで表示された。

B側の実OpenSSHでは、2件の `preview_helper_active` をキュー投入前に保留した。片方を閉じると、該当呼出しに `preview_changed` が返り、続く同じチャネルの一覧に残った依頼IDだけが載った。残ったiframeと上流WSでエコーを受け、新しい接続が出ないことを確認した。

## 配布候補

`258ca7ff` の別worktreeで7コマンドがすべて通過した。プロトコル24件、CLI93件、サーバープレビュー68件、配布アセット5件、機器WS8件、Vue555件を実行した。サーバーと機器の重複3件を除いて750件。通常の単体実行から除外されるBの試験用サーバーは実OpenSSH試験が起動した。ChromiumのペインCLI経路と既存手動プレビューを合わせ、合計752件。配布Vueの型と書式検査も通過した。

## 個別の閉鎖と共有接続の競合

- ブラウザー側のCloseが現在の依頼を特定した直後で保留した。実Unix接続を切ってサーバーがEOFで元のゲートを閉じた後、Closeは `preview_not_found` を返した。同じブラウザーWSで受理済み表示の情報を取得し、同じヘルパーの一覧から残った依頼を取得した。
- Bの実Chromeで2件を受理し、片方のアプリWS返信をキューに入れる前で保留した。該当表示を閉じると、同じ実SSHチャネル、RPC ID、stream IDに対応する結果は `preview_changed` だけだった。選択し直した残りの同じアプリWSでエコーが続き、新しい上流接続が出ないことを確認した。
- サーバープレビュー69件、実Chromium／OpenSSHのペイン経路は成功。二つの拒否処理を外すと両回帰試験が失敗した。[点検と生出力](review.md#t6の点検)

修正の配布候補 `e4de3b6f` は、別worktreeのリリースで7コマンドがすべて通った。プロトコル24件、CLI93件、サーバープレビュー69件、配布アセット5件、機器WS8件、Vue555件。重複3件を除き751件。Chromiumと実OpenSSHのペインCLI経路、既存の手動プレビューを合わせて753件。型・書式も通過した。
