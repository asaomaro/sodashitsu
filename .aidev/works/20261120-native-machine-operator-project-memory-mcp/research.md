# 調査 — 担当からBの依頼元ペインにメモを残す

## 現行の所有と上限

- ローカルバインドのメモは `.soda/agent-memory/<pane UUID>/`。現行RustはHTTPで一覧・読取り・書込みを提供し、バインドとその版を認可に使う。名前128バイト、1ペイン200件、本文256 KiB、SHA-256版、最大HTTPフレーム2 MiB。ファイル名をパスと区別し、ファイル種別、所有権、ハードリンク、権限ビットを検査する。 [メモの型](../../../crates/protocol/src/work_memory.rs) [ファイル処理](../../../crates/server/src/runtime/work_binding/memory.rs)
- Bで依頼を作成した元ペインは `Target.binding.pane` にある。起動後のAの担当runは別の識別子。Bの `ProjectAccess` は実プロジェクト、現在の依頼、担当run、相手Actorとクレームを確認する。Bの元ペインはこのレコードから選べる。 [Bの対象](../../../crates/server/src/runtime/tasks/targets.rs) [固定プロジェクトのアクセス](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs)
- 通常バインドの所有者は同一サーバの書込みとバインド更新を直列化する。専用B経路から同じ領域へ操作を加えると、通常バインドのロックだけでは最新の版と件数を守れない。既存の永続化部品には私用ディレクトリの `LockLease` とアトミック配置の `PreparedWrite` がある。 [通常バインドの所有](../../../crates/server/src/runtime/work_binding/mod.rs) [永続化ロック](../../../crates/persist/src/lock.rs) [配置](../../../crates/persist/src/atomic.rs)

## 変更箇所と検証

- ファイル操作を既存のバインド検査と分けて共有し、メモ領域の所有ロックを同じファイル処理から取得する。Bでは現在の固定ルートをpinして元ペインを選び、commit gateでBの認可を照合する。ルートの消失と中断は既存の固定プロジェクトの規則で扱う。
- A側は既存のUnix公開と連携し、読み取りと保存の結果喪失を分ける。結果が不明な保存は自動で再送せず、現行の担当から本文と版を再読取りできる。MCPには現在の利用者が名前を指定できる一覧・読取り・書込みだけを追加する。 [同梱MCP](../../../crates/sodactl/src/work_mcp.rs) [既存の編集公開境界](../20261120-native-machine-operator-project-edit-mcp/test-result.md)
- 開始前の現行 `cargo test --lib work_memory` は12件通過。HTTPの本文上限、版付き保存、実際の配置後の失効、領域・件数の競合を含む。通常バインドの既存結果とB専用の新しい操作を両方検証する。
