# 調査 · LinuxのTUIから手元の稼働サーバーへ接続

- 固定TypeScript `packages/server/src/launch/tuiCommand.ts::runTuiCommand` はTTYを先に確認する。 `findOrStart.ts` は固定state dirについて現在のロック・生存・readyを照合し、手元の認証からサーバーへ入る。Rust版では現在の状態と認証を根拠にする。
- `crates/server/src/runtime/storage.rs::ServerLease::acquire` は絶対パスを検証し、所有する0700のディレクトリの通常の0600ファイルを排他ロックする。別ディレクトリ、シンボリックリンク、ロックの所有者・ファイル変更を区別する。
- `crates/server/src/runtime/bridge/endpoint.rs::Record` は実サーバーのUUIDとabstractアドレスを持つ。 `root_snapshot` と `read` はディレクトリと記録の所有・mode・リンク数・同一性を検証する。 `bridge::endpoint::Located` は接続相手のUIDを照合する。既存のbridgeはリモートの限られた操作を担うので、TUI接続の認証をbridgeの命令に追加するとその境界を追う必要がある。
- `crates/server/src/runtime/pane_invocation.rs::Endpoint` はabstract Unix listener、 `peer_is_owner` と期限・同時数上限、停止時の回収を既に実装している。接続元ペイン用の認証は、その機能のまま使う。
- `crates/server/src/auth/state.rs::Command::IssueSession` と `auth/worker.rs::issue` が通常セッションを発行・保存する。同じworkerの `ResetToken` が即座に旧セッションを失効させる。ユーザー向けHTTPログインは `runtime/http.rs::login` がトークン検証を通じて同じ通常セッションを取得する。
- `crates/server/src/bin/soda.rs::terminal_viewer` と `crates/tui/src/view.rs::run_tab` が現行TUIの端末モード、入力、管理WSを扱う。現在の入口は、明示URL・ペインまたはタブのUUIDと環境のセッションを求める。

## 次の設計で照合する点

- 同じユーザーの別state dirへ現在の `bridge.json` がコピーされても、借りたUUIDだけで別サーバーへ入らないよう、サーバーの既存state dirのdevice・inodeと、接続側が実際に開いた根ディレクトリの組を同じ接続上で照合する。型は `crates/persist/src/file.rs::Identity`。
- `crates/server/src/runtime/transport.rs::serve` は汎用AsyncRead/AsyncWriteで既に通常HTTPとWS upgradeを処理する。 `crates/management-client/src/loopback.rs::Loopback::upgrade` はHyperのupgradeから型消去済みのWSを返す。 `crates/tui/src/connection.rs::send` と `connection/clipboard.rs::send_clipboard` は別のHTTP経路を開くので、状態を明示したTUIは全経路で同じ検証済みUnix接続を使う必要がある。これでポート再利用後のサーバーへセッションを送らずに済む。
- `AuthService::credential_version` と `IssueSession { expected_version }` を同じ認証世代に固定できる。認証の発行が要求者の切断と競合する場合の所有と回収は設計に含める。
