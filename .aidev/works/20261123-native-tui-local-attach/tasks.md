# タスク · LinuxのTUIから手元の稼働サーバーへ接続

通信・所有・認証を扱うT1〜T3は個別に独立点検する。T4は全体の横断点検で扱う。

- [x] T1 · 固定長の要求と応答を共有する。
      対象: `crates/protocol/src/local_tui.rs` と単体検証。
      依存: なし
      AC: AC1, AC2
      版、操作、UUID、root、数値ループバック、資格情報の長さと解析境界を照合する。

- [x] T2 · 稼働サーバーがローカル接続の所有と失効を扱う。
      対象: `crates/server/src/runtime/bridge/`、`runtime/transport.rs`、`crates/server/src/auth/state/local_terminal.rs`。
      依存: T1
      AC: AC1, AC2, AC3
      UIDと同一rootを確かめ、メモリー内の発行と通常HTTP/WSを使う。停止・期限・発行済み応答不能・受領後の切断・接続枠を試験する。

- [x] T3 · CLIとTUIの実接続を同じサーバーへ束縛する。
      対象: `crates/server/src/bin/soda.rs`、`crates/tui/src/connection.rs` と `connection/`、`crates/management-client/src/loopback.rs`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      端末と指定rootを先に確認する。HTTPとWSを同じ接続先へ束縛し、通常終了時にセッションと端末を扱う。

- [x] T4 · 実端末で認証と接続の所有を観測する。
      対象: `scripts/smoke*`、`docs/tui.md` と固定候補の検証記録。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      二実サーバー、別UID、写した記録と停止後の状態、失効、途中終了、明示URLの既存手順を確かめる。
