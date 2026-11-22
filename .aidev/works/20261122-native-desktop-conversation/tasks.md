# タスク · Linuxのネイティブ会話ウィンドウ

T1とT2は認証・現在性・所有権に関わるため独立点検する。T3は横断点検と最終独立レビューで確かめる。

- [x] T1 · 既存管理WSで会話の現在性を照合して本文を読む。
      対象: `crates/desktop-assistant/src/conversation.rs` と検証、現行の会話応答の型。
      依存: なし
      AC: AC1, AC2, AC3
      購読と要求を紐付け、受領したページを制限内で組み立てる。失効・接続交代・閉鎖を扱う。

- [x] T2 · GTKの会話ウィンドウと起動をつなぐ。
      対象: `crates/desktop-assistant/src/main.rs` とGTK会話ウィンドウ。
      依存: T1
      AC: AC1, AC2, AC3
      通常CLIから起動し、表示状態、スクロール、手動更新と閉じるを現在の接続に結ぶ。

- [x] T3 · 実GTKの表示と管理セッションの終了を観測する。
      対象: `scripts/smoke`、隔離した実会話記録とGTK試験、`docs/desktop-assistant.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      実記録、複数ページ、順序、文字列、失効、接続の交代とPTY継続を確かめる。

- [x] T4 · 古い応答の処理直後と表示中の実行交代をGTKで観測する。
      対象: `scripts/smoke_desktop_conversation.py`。
      依存: T3
      AC: AC2, AC3
      新旧応答を別々に保留する。旧応答後も新応答まで本文を表示しないことを確認する。表示中の実行を止め、新しい実行を開始しても古い窓は空のままにする。
