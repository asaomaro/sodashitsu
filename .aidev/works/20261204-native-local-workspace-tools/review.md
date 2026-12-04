# レビュー記録

## タスク点検ログ

- [must][conv:-] T1 R1 `crates/apps/src/project_reply.rs:126`: 未知error codeのconfig journalを受け入れ、CLIで確定拒否と扱える。既知config errorを有限化し、未知応答をID付きunknownとする。修正済み（R2再点検0）。
- [must][conv:-] T1 R1 `crates/sodactl/src/workspace.rs:184`: 401/403の本文を検証せずnot_sent/auth拒否とし、送出後にもそのphaseを保持する。既知status/codeの厳密照合と送出後unknownを分ける。修正済み（R2再点検0）。

T1 R2: 修正差分と実TCP fixtureを別contextで再点検し、指摘0。検証の実行はrootが引き続き担当する。
