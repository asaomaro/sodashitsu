# 検証結果 · Linuxの端末版から指定したペインに入力する

## 入力とペインの範囲

実サーバーの通常ログイン、管理WS、別々の2つのローカルペイン、外側TTYを使った。最初の投影の確定を保留し、確定前の通常キーと、確定をまたいだ貼り付けが対象PTYに届かないことを照合した。その後のUTF-8の分割、制御キー、単独Escape、DECCKMに従う矢印、端末報告の除外、貼り付け中の改行とCtrl+B qを、内側PTYが実際に読んだバイトと比較した。管理WSのペイン・run・正規base64url、テキストペースト一件ごとの境界、別ペインの継続、ACK後の入力を照合した。

外側TTYに64KiBを超える端末報告を連続送信し、同時に対象端末のモード更新を描画して通常キーが届くことを確認した。外側のブラケットペーストを自分で有効にした場合は終了時に解除した。元から有効な場合は同じ状態を保った。恒久解除を報告した端末では、属性を戻して終了理由と終了コード2を確認した。閲覧専用の既存起動は別の実PTY試験で確認した。

## 応答待ちと終了

応答を保留したまま次のキーを送り、最初の要求だけを管理WSと実PTYで確認した。正常応答の解除後は待っていた入力を受理した。切断と10秒の応答期限では保留中の入力を送らず、端末を復元した。ペインの停止と再起動では同じペインのrunが変わり、保留分が新しい実PTYへ入らず、新しい接続からは別の入力が届いた。

## 負対照

- 分割OSC・DCS、通常CSI応答、上限を超えたCSIの単体試験は、旧デコーダーでは3件失敗し、修正後に9件通過した（`/tmp/soda-native-tui-input-t1-negative.log`、`/tmp/soda-native-tui-input-t1-positive.log`）。
- 恒久解除の外側ブラケットペーストを報告すると、旧操作CLIは終了理由を表示しなかった。配布入口と同じ実PTYの旧デバッグ版で再現した（`/tmp/soda-native-tui-input-t3-negative.log`）。
- 外側TTYの描画をカーネルで停止し、その間に上限を超えるペーストを送った。旧実装は描画再開後に拒否を表示しなかった（`/tmp/soda-native-tui-input-stalled-notice-negative.log`）。

## 未検証の穴

Linuxのローカル単一ペインが対象。IMEの実機入力、修飾キー拡張、複数ペインの切替、長い貼り付け、画像・マウス、他OS、自動起動と再接続は後続に残る。

## 固定候補と横断回帰

- `a2113138` は外部worktreeからTUI23件、管理WSと実PTYの12件（61秒試験は既受入候補で実施）、閲覧・操作の配布バイナリと起動確認5本に成功した（`/tmp/soda-native-tui-terminal-input-fixed-a2113138.log`）。
- 横断修正後はローカルの配布入口と同じデバッグバイナリで、外側TTYの物理書込み中に生じた上限超過の拒否が画面に残った。実応答を保留したログアウトでは後続の入力要求がなく、対象実PTYの読取記録も増えなかった（`/tmp/soda-native-tui-input-cross-positive.log`）。
- 固定候補 `8fa58bc7` は外部worktreeからTUI23件と、停止中の拒否および保留入力付きログアウトを含む閲覧・操作の配布実PTY、起動確認4本に成功した（`/tmp/soda-native-tui-terminal-input-fixed-8fa58bc7.log`）。
- 最終レビューの負対照は、遅着する端末応答、受付前から遅着するペースト、不正UTF-8の3件が修正前に失敗した。修正後のTUI単体26件で同じケースが通過した（`/tmp/soda-native-tui-input-final-r1-negative.log`、`/tmp/soda-native-tui-input-final-r1-positive.log`）。

## 失敗の証跡

固定候補 `ec3e4978` の単体26件は通過した。外部worktreeの操作用スモークは、直前の拒否表示が消えた描画の出力も現在の保留描画の出力とみなしたため失敗した。対象の投影だけを観測するよう試験を修正して再検証する（`/tmp/soda-native-tui-terminal-input-fixed-ec3e4978.log`）。

```text
test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s

$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-terminal-input
Traceback (most recent call last):
  File "/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/scripts/smoke_terminal_input.py", line 339, in <module>
    main(str(Path(sys.argv[1]).resolve(strict=True)))
  File "/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/scripts/smoke_terminal_input.py", line 224, in main
    assert not select.select([terminal.fd], [], [], 0)[0]
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
smoke: fail (exit 1, 4 本)
```

## 追試

初回ACK前のペースト開始を全5箇所で分割し、期限を越えて残りと本文が届いても次の通常キーだけが出ることを照合した。CSI導入の2バイトと、受付前の単独ESCの続きも別に確認した。修正前は2件が失敗し、修正後はTUI単体28件が通過した（`/tmp/soda-native-tui-input-final-r2-negative.log`、`/tmp/soda-native-tui-input-final-r2-positive.log`）。
固定候補 `a7a1db78` は外部worktreeのTUI28件、配布版の実PTY両モードと起動確認4本に成功した（`/tmp/soda-native-tui-terminal-input-fixed-a7a1db78.log`）。最終独立再レビューでは受付前の単独Escapeの後で普通の角括弧テキストを消す退行が見つかり、旧候補の追加単体試験が失敗した（`/tmp/soda-native-tui-input-final-r3-negative.log`）。
- 受付前にEscapeを押してから、受付後に普通の `[x` と `[A` を打つ候補では、新しい文字を保持した。別のケースでは認識した端末応答、開始の全分割、期限後の貼り付け、単独Escape、Alt+[の後続文字を確認した。関連修正後は単体29件通過（`/tmp/soda-native-tui-input-final-r3-positive.log`）。
- `59907090` は外部worktreeのTUI29件と配布版の実PTY両モード、起動確認4本を通過した。独立再点検で角括弧の後の小文字が空引数の端末応答と誤認される問題が残り、既存の実行候補に追加の単体試験を掛けると失敗した（`/tmp/soda-native-tui-terminal-input-fixed-59907090.log`、`/tmp/soda-native-tui-input-final-r4-negative.log`）。
- 独立した原因調査を受け、遅れたCSIについて、実際の応答の引数・末尾を照合してから除外する処理に切り分けた。通常の角括弧の小文字26種と数字・記号を含む入力を、0、24、25、26、200msおよび一括・1バイト分割で確認した。TUI単体30件が通過し、実際の端末応答を除外し、貼り付けの境界を保持する試験も通過した（`/tmp/soda-native-tui-input-final-r4-positive.log`）。
- `f52a9773` は外部worktreeでTUI30件、配布版の操作・閲覧の実PTYと起動確認4本に成功した。最終点検でOSCの認識が受付をまたぐ場合に残りを送る退行を確認した。追加試験で実報告の本文とBELが普通キーになることを再現した（`/tmp/soda-native-tui-terminal-input-fixed-f52a9773.log`、`/tmp/soda-native-tui-input-final-r5-negative.log`）。
- 文字列応答の認識を共有し、キュー受付をまたいだOSC・DCS・APCを全分割位置と複数の待機時間で確認した。普通の文字、途中のCSIから先へ届いた新しい文字も保持した。単体33件に成功した（`/tmp/soda-native-tui-input-final-r5-positive.log`）。旧配布版はOSC応答を送った実PTYで後続文字だけになる条件に失敗した（`/tmp/soda-native-tui-input-osc-release-negative.log`）。
- `74d363b4` はTUI33件、操作・閲覧の配布版実PTYと外部起動確認4本に成功した。未確定のOSC候補に似た通常の `]123` が後から届くと、再読の期限がなく以後のキーが消える問題を追加単体試験で再現した（`/tmp/soda-native-tui-terminal-input-fixed-74d363b4.log`、`/tmp/soda-native-tui-input-final-r6-negative.log`）。
- 未確定の候補を最初の新バイトから150ms・最大128バイトに制限した。確定しなければ新しい入力だけを戻し、連続分割で期限が延びず、不正な制御バイトはローカル終了として扱えることを確認した。既存の応答・貼り付けの全分割とあわせてTUI単体37件に成功した（`/tmp/soda-native-tui-input-final-r6-positive.log`）。旧配布版は普通の括弧テキストの実PTY検証で失敗した（`/tmp/soda-native-tui-input-literal-prefix-release-negative.log`）。

## 最終の起動確認

固定候補 `7c997401` でTUI単体38件、配布バイナリの操作・閲覧を別のworktreeから再検証した。応答に似た普通の `]123` と `P1`、分割された本物の応答、不正UTF-8、内外の実PTYの初回ACK境界と終了を観測した。以前の固定候補の管理WS・実PTY12件と合わせて52件が合格した（`/tmp/soda-native-tui-terminal-input-fixed-7c997401.log`）。

```text
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
smoke: pass (exit 0, 4 本)
```
