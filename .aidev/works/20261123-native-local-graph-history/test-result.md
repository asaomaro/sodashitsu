# 検証 · ローカル配送履歴

固定コミット `bc4001c8`。離れた作業ツリーで配布のVueとRustサーバーを使った。隔離PTYには試験用の端末プログラムを使う。

- AC1。管理WebSocketで確定した実PTYから本文とEnterを受けた後、送信済みが1件とプレビューを読めた。手動入力が本文の後に入った試験では、Enterがない実バイトと（部分、プレビューなし）1件をチェックした。永続化の失敗では書込みなしで予約失敗1件。実PTYの書込みが終わった後に所有者の確認応答を試験側で落とし、実際の本文・Enterがあっても履歴は結果不明1件だけでプレビューを返さず、再取得しても増えなかった。上限で見送った完了は理由「回数上限」で記録した。
- AC2。51件目で受付順の最古を除き、同時刻は受付順、逆行後も保持は受付順・取得は壁時計順。Unicodeの200スカラーと、エスケープを伴う6400件入力に対する実JSONのバイト上限を確認した。上限内で最新の連続した行を返し、次の1行を追加すると実エンコーダーが上限を拒否した。回数上限で停止表示となった線でも履歴を読めた。再起動では空、削除後に同じIDを取得しても空とした。
- AC3。初回画面の読込み、送信済みの文面、部分の理由とプレビューなし、更新、再接続後の空表示、閉じたときのフォーカスをChromiumで確認した。線切替の応答順を中継で変え、古い実接続の応答を保持したブラウザーの受信コールバックにも渡した。線を切り替えた後の古い応答の拒否は実ChromiumのDOMとフレームで判定した。表示用の複数結果を作った箇所では実管理応答の結果だけを中継で差し替え、実配送との照合は前段のRust試験で実施した。
- AC4。認証なしの接続、現在のブリッジ端末接続、返答直前の元接続の失効、上限外フィルターと削除・再起動を確認した。独立点検で見つけた設定結果不明時の待機取消が一度であることを確認した。

## 固定コミットの起動確認

配布用バイナリ、Rust関連60件（グラフ36件と端末所有者34件の重複を除く）、Vueの型検査と配布アセットの一致、Vitest 618件、実Chromium 9件が通過した。

## 負の対照

固定作業ツリーで各境界を一時的に外した。初回の設定取得を省くと返答の発行点へ到達せず、確定不能時の取消を省くと待機だけが残り、部分書込みを送信済み扱いにすると実端末の試験が送信済みを検出した。3件とも対象試験が失敗し、各終了値は101。実行後は固定版との差分がないことを確認した。

初回の実WebSocket試験で設定を読み込む前の履歴要求が発行点に達しなかった。現在の履歴取得で設定を確認してから取得し、固有の接続資格を返答時に再検証するよう修正した。結果不明の試験では、確認応答を実書込みより先に落とすと受付中の入力も失効して終端バイトを受けられなかった。実書込みの終端後に確認応答を落とす試験に改めた。初回失敗と修正後のレポートを保存した。[生のログと再現手順](evidence/local-graph-history-validation.tar.gz)

## R1の差し戻し

固定作業ツリーのVue型検査で、試験用のブラウザー拡張プロパティの型が一致しなかった。

```text
tests/graph-links.spec.ts(415,19): error TS2352: Conversion of type 'Window & typeof globalThis' to type 'Window & { historyTestSockets: WebSocket[]; releasePreviousHistory?: ((data: string) => void) | undefined; }' may be a mistake because neither type sufficiently overlaps with the other. If this was intentional, convert the expression to 'unknown' first.
  Property 'historyTestSockets' is missing in type 'Window & typeof globalThis' but required in type '{ historyTestSockets: WebSocket[]; releasePreviousHistory?: ((data: string) => void) | undefined; }'.
smoke: fail (exit 2)
```

型の修正後に同じ試験を配布候補で型検査・実行した。
