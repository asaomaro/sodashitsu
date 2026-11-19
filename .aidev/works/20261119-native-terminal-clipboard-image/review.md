# 独立点検 — 端末のクリップボード画像

### T1

CHECK: ok
FINDINGS: 0

4形式の宣言と署名の照合、16MiB、保存名の完全UUID、絶対UTF-8パスと制御文字を点検した。

### T2

CHECK: ok
FINDINGS: 0

通常画面の接続と実runの所有を確認する。本文読取り中の切断と再受付、回収対象の名前・権限・型、非公開の保存先を独立点検した。実HTTPで上限ちょうどの保存と1バイト超過の拒否も確認した。

### T3 R1

CHECK: findings
FINDINGS: 2

- [must] フォーカスを失った後、画像の入出力を中止しても後続の保留キーが旧端末へ届く。画像と同じ保留を破棄する。 — 根拠: `web/src/client.ts` [conv:-]
- [should] 変換中の貼り付けを通常のテキスト貼り付けとして消費していた。変換中は現在の入力へ割り込まず、テキストや画像を端末へ送らない。 — 根拠: `web/src/components/TerminalPane.vue` [conv:-]

### T3 R2

CHECK: ok
FINDINGS: 0

画像の依頼と後続の未送信キーを同じ入力キューで扱う。フォーカスを離れると通信と保留を破棄する。Ctrl+Vの元のキーとKittyのリリースは、画像を読めなかったときだけ、元の順序で送る。IME中の通常貼り付けはPTYへ流さない。

### cross R1

CHECK: ok
FINDINGS: 0

通常ログイン・同じ画面と実runの確認から、直接本文・非公開保存・回収、画面の現在入力に至るまでの結線を点検した。保存中断と再受付、保存した画像のブラウザーからのPTY入力、フォーカスとIMEの再現、上限を含む。

### 独立最終 R1

REVIEW: changes
FINDINGS: 4

- [must] 実行中の転送を停止し、同じペインの新しいrunに変えた場合の試験が不足。旧パスと保留が届かず、新しいrunで入力できることを確認する。 — 根拠: `requirements.md` AC5、Rust/Chromiumの配布記録 [conv:-]
- [must] 公開直前は状態ディレクトリの実体だけを照合するため、準備中に `server.lock` が交換されても公開できる。保持リースを再照合する。 — 根拠: `clipboard_images/storage.rs` [conv:-]
- [must] 異常終了後の準備ディレクトリが回収対象に含まれず、繰り返すと残り続けて容量と走査の上限を押す。正確に照合した準備物を回収する。 — 根拠: `persist/atomic.rs`、`clipboard_images/storage.rs` [conv:-]
- [should] 画像が無い場合のCtrl+Vでリピートを捨て、フォーカスを離れた後にKittyの解放が別ペインへ渡ることがある。元の順序とスコープを保持する。 — 根拠: `TerminalPane.vue`、`keyboard.ts` [conv:-]

### T5

CHECK: ok
FINDINGS: 0

同じ通常画面を残したまま現在runを停止し、途中の本文が409となり、新runでファイルを保存できることを実HTTPで確認した。実Chromiumでは、停止前に保留した応答とキーが新しいrunへ届かず、実PTYの新しい入力が表示された。
