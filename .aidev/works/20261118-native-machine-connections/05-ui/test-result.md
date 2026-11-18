# テスト結果: 接続先のVue画面

## T1 公開契約と管理クライアント
- `vue-tsc --noEmit` と9件の関連Vitestが成功した。接続先・起動・物理接続と操作の照合、既知拒否と結果不明、8 KiB送信上限、重複形式と不正SSH宛先を検証した。
- 回帰の境界8件を個別に変えて型検査通過・指定ケース失敗・元bytes/SHA復元を確認した。生ログは `negative/t1/` と `negative/t1-r2/`。
- root WebSocketと実ブラウザーへの結線、接続先ビューの切替は後続タスクで確認する。

## T2 接続元と選択中のワークスペースの所有
- `vue-tsc --noEmit`、Vitest 491件、Rust HTTP 4件が通過した。typecheck・buildを含め、接続元購読の拒否と不正ACK、古い応答body、復旧中の新しい物理接続、realmの一致を確認。
- 実SSH + Rust 2台 + CLIで、scopeの物理IDを省略したHTTPの拒否、誤った物理IDでのread・変更の拒否、通常経路を確認。Aで照合に使うヘッダーはBへ転送しない。
- 5件の制限を変えた試験で型検査通過・指定FAILED・元bytes/SHA復元を確認した。記録は `negative/t2/` と `negative/t2-r2/`。
- 初回の接続復旧検証では、同一realmに復旧しても端末DOMの比較が失敗した。表示用の前回runを、現在の入力権限と分けて保持するよう変更した。失敗の生ログを `t2-terminal-identity-failure.log` に記載。
- 現行buildのserved Chromiumで4件が通過した。実A/Bの同UUIDで接続先を分離し、元peer/realmに再接続しても端末DOMを維持し、前後の入力がBだけに届いた。JS/CSSの配信バイトはbuildと照合。既存localのログイン、IME・貼り付け、切断時の非再送、ログアウトも確認した。
