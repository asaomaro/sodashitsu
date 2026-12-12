# 設計・実装判断: WSLg 上でのネイティブデスクトップ表示の実機確認・正式受入（T10.01.linux-wsl）

- **D1 (製品コード変更なし)**: 固定 release バイナリー `target/release/soda`・`target/release/soda-desktop-assistant` は `GDK_BACKEND=x11`（`DISPLAY=:0`）でそのまま実機 WSLg 上の 7 ネイティブ GTK 画面すべてが起動・認証済みサーバー接続・通常閉鎖（exit `0`）まで通過したため、製品コード変更は行わなかった。
- **D2 (非空虚な接続完了観測)**: `portrait --live` は `"立ち絵の状態"` ノードの `Atspi.Text.get_text(..., 0, -1)` で接続後テキスト（`"担当がいません"`）を実測し、`notices` は `"入力待ち 0件"`、`conversation` は `"現在の会話はありません"`、`reminders` はスナップショット後の `"予約"`/`"届いたお知らせ"`/`"新しい予約"`（`SENSITIVE`）＋定常 `"接続中"` およびエラー文言不在を確認した。
- **D3 (隔離 `HOME`/`XDG_*` と `T10.03` 不変)**: `soda`・`soda-desktop-assistant` 双方に `0700` の一時 `HOME`/`XDG_*` を分離し実設定を不変更に保った。また `screenshot` サブコマンドも 7 画面網羅として確認したが、`docs/migration/progress.json` は `T10.01.linux-wsl` のみを `accepted` とし `T10.03` は変更していない。
