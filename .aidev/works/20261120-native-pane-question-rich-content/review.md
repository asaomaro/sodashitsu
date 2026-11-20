# 独立点検

- requirements R1 · 定義順と不正な条件、比較するビューと発信元、HTTPSの許可境界、媒体の容量、成果物と再生の役割、準備を中断して枠を再利用する観測を明記した。
- requirements R2 · 指摘0件。
- design R1 · 定義順の採用、準備と失効の所有、分割の照合、隔離枠の本文送信を明確にした。
- design R2 · 指摘0件。受け入れ観測の表は tasks で aidev が読み取れる箇条書きに改めた。
- architecture R1 · Vue・A・B・元CLIの往復、検証拒否と停止を含む状態遷移、最後の媒体参照までの予約を明記した。
- architecture R2 · 指摘0件。
- tasks R1 · 画像・音声と成果物の有効化時点、分割取得と中継の検証範囲、隔離した実SSHと配布資産の担当を明記した。
- tasks R2 · T5の入口を対象欄に追記した。

## タスク点検ログ

- T1 R1 [must] 空の任意 `text` をRustとVueの両方で条件から外し、明示の空文字と省略を共通fixtureで試した。 [conv:-]
- T1 R2 · 指摘0件。
- T2 R1 [should] 横のコード枠へTab移動する際は、フォーカスしていた候補を維持する。 [conv:e2e-observe-browser]
- T2 R1 [should] diffの色分けは連続する同じ色をまとめて最大256要素に制限し、残りの本文も文字として表示する。 [conv:-]
- T2 R2 · 指摘0件。
- T3 R1 [should] MP4系の識別は有効な `ftyp` と対応する音声ブランドを確認し、HEICや短い偽ヘッダーを拒否する。 [conv:-]
- T3 R1 [should] 同じパス・形式の選択肢画像と成果物画像は一つの媒体にまとめ、24MiBちょうどでも同じIDを使う。 [conv:-]
- T3 R2 [nit] 媒体キーの変更で不要になった発信入力の比較トレイトを外した。 [conv:-]
- T4 R1 [should] URLの正規化で空のuserinfoが消える場合も解析時の通知を検査し、名前解決に進めない。 [conv:-]
- T4 R1 [should] 同じ名前解決、検査、TCP接続の順を試験にも使い、リダイレクト後に非公開応答が混ざれば接続が起きないことを再現する。 [conv:-]
- T4 R1 [should] 実TLSの受信で8MiBちょうど、宣言での超過、分割での超過と回収を確認する。 [conv:-]
- T4 R2 · 指摘0件。
- T5 R1 [should] 相対パスの絶対化では成分を保持し、Linuxがシンボリックリンクの後の親ディレクトリーを解決する。 [conv:-]
- T5 R1 [should] 実WSの符号化と転送受付の間で待機し、別の画面で質問を取り消してから旧分割の拒否と容量回収を観測する。 [conv:-]
- T5 R1 [should] 遅延した応答を実ブラウザーで受け取った後、Blob URLを作らないことを確認する。開き直した質問では新しく作成する。 [conv:e2e-observe-browser]
- T5 R2 · 指摘0件。
- T6 R1 [should] HTML書き込みによる二回目のloadと即時遷移を区別するため、元のポートで新しい照合値の返信を待つ。失効時は枠を閉じ、枠にあったフォーカスをタブへ戻す。 [conv:regression-negative-control]
- T6 R1 [should] 外部遷移では到達可能な別サービスに向かう要求が `frame-src` で拒否されることと、実HTTPでゼロ件を観測する。同一オリジンへの遷移は実ブラウザーの要求ヘッダーを別途確認する。 [conv:e2e-observe-browser]
- T6 R2 · 指摘0件。
- cross R1 [should] 登録済みのAからBの質問・run・媒体IDを指定して拒否を観測する。実SSHの切断で以前のBlob URLが使えなくなり、再接続後の表示は新しい取得に基づくことを確認する。 [conv:e2e-observe-browser]
- cross R1 [should] 音声はTabとSpaceの実キー入力から操作し、再生位置と一時停止、CLIの保留を観測する。 [conv:e2e-observe-browser]
- cross R2 · 指摘0件。
