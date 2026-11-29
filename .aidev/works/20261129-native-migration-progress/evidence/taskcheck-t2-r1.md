CHECK:findings
FINDINGS:1

- [must] 過去版の検証が現在の親台帳の全IDを要求するため、新しい製品領域の行を追加した基準版への更新時に `--previous` が失敗し、版間比較不能と旧新分母を表示できない。`main` は旧入力も `validate` に渡し（scripts/migration-progress.py:216）、同関数は行番号照合を免除しても現行親台帳のID集合を旧入力に要求する（scripts/migration-progress.py:113、scripts/migration-progress.py:115）。初版の旧JSONは追加行を持たないため拒否される。設計は新領域追加時に旧新分母の併記を要求している（.aidev/works/20261129-native-migration-progress/design.md:29）。旧入力のID照合はその履歴時点に依存しない条件に分け、現行入力の親台帳照合を維持する必要がある。 [conv:-]

分数の加算・重み合計、同版定義固定、版変更理由、現行の行番号照合、生成区間の照合を静的に点検した。正式報告との結線はT3後のcross対象。テストや外部sourceは実行・参照していない。
