# 判断の記録

## D1: 利用者の操作単位とfull/autonomous

- 背景: 親移行のT9.03.notification-historyが未受入。利用者は全移行の自律継続と、作業を細分化しすぎない方針を指定した。
- 決定: 現機器の通常TUIで作業先をまたいで未処理通知を見つけ、元の有効な実行へ戻る一連の操作を一つのfull/autonomous workにする。サーバー・型・TUI・実PTY受入を同workに置く。
- 理由・代替案: 状態・購読・失効・入力先に関わるためlightに該当しない。固定TSのdocs/tui-parity.md H29e/fとNotificationList.tsは未処理の一覧であり、別の監査履歴DBを新設する根拠はない。rootが元コードを直読して確認した。
- 影響: 上流Sol medium、実装・テスト等Terra medium。rootが工程記録・一次照合・実行・検証・Gitを所有し、独立点検を通す。台帳は証拠に合う範囲だけ更新。既存のworkspace内表示は回帰対象。初回移行・TS互換処理を含めない。
