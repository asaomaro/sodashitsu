# 検証記録 — 複合型のペイン内質問

## T1〜T4

Rustの型では最初の8件に最大の表を追加し、9件が成功した。表を最大構成にした試験で、JSONの1500ノード上限はLimitを返し、2048ノードにした後はフォームと専用ソケットの往復に成功した。[ノード上限の負対照](negative-table-nodes.log)

Rustのプロトコル10件、実サーバーとペインの対象13件、CLIの対象1件を確認した。約40KBの編集を実WSで受け付け、表の未回答を拒否してから同じ質問を解決した。質問と同じ接続でも他メソッドの過大入力は受け付けない。Vueの境界・接続の対象12件、Vueの全527件、型検査と配布用アセットの生成が成功した。

## 失敗の証跡

並べ替えをキーボードで操作すると、DOM移動でフォーカスを失った。修正前のアセットを組み込んだバイナリを使い、実Chromiumの試験で再現した。移動を始めたボタンがフォーカスを持ち、同じダイアログが開いたままでブラウザーがフォーカスを失った場合に、移動したボタンへ戻す。独立の操作で移ったフォーカスは維持する。負対照の記録は行末空白のみを取り除いた。[実出力](negative-rank-focus.log)

修正後は、実CLIとChromiumで初期文面、必須確認、IME、任意文面の消去、キーボードの順位移動とフォーカス、ドラッグ、ラジオと選択欄の行回答、編集ID、端末入力の分離がすべて成功した。

## T5

デバッグビルドの実CLIと実Chromiumの7件が成功した。10,000 Unicodeコードポイントの編集を実sodactlで起こし、10,001文字を画面で拒否してから10,000文字の更新と別のテキスト欄を同じ質問で受け取った。各応答の後に端末へフォーカスが戻り、質問内容が端末への入力に混ざらなかった。


## 受け入れ基準ごとの判定

- AC1 合格。編集の初期文面・行数、必須の空欄、任意の消去、IME、末尾空白と編集IDを実GUIとCLIで確認した。
- AC2 合格。並べ替えの既定と全件相関、上下ボタンと実ドラッグ、操作後のフォーカスを確認した。
- AC3 合格。行と質問の既定値、行ごとのラジオと選択欄、不正な回答で質問を閉じないことを確認した。
- AC4 合格。現行の登録とrun、各型混在、10,000 Unicodeコードポイント、WebSocketの用途別上限、競合・取消・再接続を確認した。
- AC5 合格。実sodactl、実サーバー、Chromiumのキーボード、IMEとドラッグの操作を確認した。端末には質問の入力を送らず、結果は実sodactlの標準出力から取得した。

## 起動確認

製品 4205d33 の隔離worktreeと専用HOMEで、Rust24件、Vue527件、Chromium7件の計558件が成功した。実sodaが現在ビルドしたUIを配信し、Chromiumから実sodactlへ結果が返った。隔離worktreeに追跡差分がなく、恒久のsmoke設定49件を元のバイト列へ戻した。記録したログは行末空白のみを除去し、元のSHA-256も保存した。[実出力](external-pane-question-structured-r1.log) [検証情報](external-pane-question-structured-r1.json)

```text
smoke: 20261119-native-pane-question-structured
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --pane-questions-web
smoke: pass (exit 0)
```

## 未検証の範囲

画像・音・コードと成果物の表示、条件分岐、SSH先の画面、独立TUIは上位計画に残る。この工程ではLinux・Chromiumで動作を確かめた。


## 独立最終レビュー後の修正

実Chromiumで行数1と2の編集欄がともに68pxになることを修正前のアセットで再現した。行数を反映する高さと画面からのフォント継承を編集欄に指定した。設定の異なる2つの欄の高さ、既定の等幅フォントと解除時の計算済みフォント、変更しない欄を編集IDへ入れない実sodactlの結果を、更新後の実ブラウザーで確認した。負対照の記録は行末空白のみを取り除いた。[実出力](negative-edit-style.log)

表示修正後の製品 7b1f967 を隔離し、同じ配布用条件でRust24件・Vue527件・Chromium7件、合計558件が通過した。恒久のsmoke設定49件を復元し、追跡差分なし。実Chromiumの高さとフォントを、現在の配布用アセットで確認した。記録のログは行末空白だけを除き、元のSHA-256も保存した。[再検証の実出力](external-pane-question-structured.log) [検証情報](external-pane-question-structured.json)

```text
smoke: 20261119-native-pane-question-structured
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --pane-questions-web
smoke: pass (exit 0)
```
