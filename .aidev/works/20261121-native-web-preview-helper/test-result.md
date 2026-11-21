# 検証 · Webプレビューの手動ヘルパー

## T1 · 要求の形とOriginの入口

プロトコルの `web_preview` 5件が成功した。指定ID以外の欄、Originやポート、nil UUID、合わない2個のIDを拒否した。Aの固定ルートへ中継するupgradeは、許可リスト外、重複および内部ヘッダーだけの公開要求でB向けのOriginを付けない。現行AのOriginだけをBの固定Hostとは別に保持する。Bの実Unix peerを使うmiddlewareの隔離入口で取得した内部型と元ヘッダーの除去を確認し、経路外、不正Origin、閉じたpeerの要求は拒否された。3件を含むRustサーバーのプレビュー関連20件が成功し、OpenSSHフィクスチャ用の1件は通常のフィルター実行から除外された。ログは `/tmp/soda-native-preview-helper-t1-protocol.log` と `/tmp/soda-native-preview-helper-t1-r2d.log`。
