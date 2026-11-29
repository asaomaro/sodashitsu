CHECK:ok
FINDINGS:0

R1の修正範囲を再点検した。現行入力は引き続き現行親台帳のIDと行位置を照合し、過去入力は現行親台帳の追加IDと行位置の照合を免除しつつ、初版IDを保持する（scripts/migration-progress.py:115、scripts/migration-progress.py:123、scripts/migration-progress.py:219）。これにより新領域追加後も旧67行を比較に渡せる。提示された回帰・負対照と復元の記録、および既存19ケースの結果を確認した。テストや対象コードの編集は行っていない。[conv:-]
