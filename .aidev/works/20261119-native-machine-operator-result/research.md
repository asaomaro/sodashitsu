# 調査メモ — 操作元の担当起動結果

- RustのBは `runtime/tasks/operator/machine.rs` の専用チャネルで `Claim` と `Check` を検査する。Bの受付台帳に世代、プロジェクトの物理ID、引受を受けたActorと引受値のダイジェストがある。 `Claim` 後は当初の本文を取り除く。この専用経路を結果の受理にも使える。
- RustのAは `runtime/operator_requests/machine.rs::Pending::finish` が `Activation` を一度確定する。実PTYを起動した場合はHubが子を現在のペインに取り付けた後に成功を返す。結果通知はAの記録や所有の確定から分け、同じ操作の `Claim` を繰り返す必要がない。
- Bのアプリは `task.operator_status` を使い、Rust/Node SDKの両方が現在の `extension_operator::Summary` を検証している。Bの一覧で公開する状態は保留と拒否。担当の起動結果は元の拡張の照会だけに保証して、画面の一覧を従来の選択に保てる。
- 元プロジェクトの `docs/plugin-agents.md` の「状態と追加指示」は、起動結果の取得を担当の作業中状態、追加指示、接続先の作業ツールと区別している。Rust版では既存の現行DTOを使い、状態の機能だけ受け継ぐ。
