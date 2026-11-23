# 調査 · Linuxで引数なしのsodaを起動する

- 固定TypeScriptの `packages/server/src/launch/tuiCommand.ts::runTuiCommand` がTTYを先に確認する。 `findOrStart.ts` が既存のstate dirと持ち主を探し、必要な場合だけ子を起動し、同時起動時のロック競合と準備待ちを処理する。
- 固定TypeScriptの `spawnDetached.ts` はPOSIXで端末から切り離したプロセスを作る。 `serveEnv.ts::detachedServeEnv` がSSHや外側端末の一時的な環境を取り除く。稼働中の子と最初のターミナルは別の寿命を持つ。
- Rustの `crates/server/src/bin/soda.rs::run` は `serve` の初回にstderrの `token_created` とstdoutの `ready` を順に発行する。 `runtime/storage.rs::ServerLease` が状態ディレクトリに保持するロックを使い、二番目の起動は `StateInUse` で止まる。 `runtime::local_terminal_session` が同じユーザーの既存サーバーを検証してTUIへ渡す。
- `crates/domain/src/model.rs::Snapshot` は `focus` と各workspaceの `active_tab_id` を持つ。 `runtime/panes/hub.rs` は認証を含む状態変更を順に処理する。 `runtime/http.rs::create_workspace` が既存の初回PTY生成を呼ぶ。空の場合の作成と既存選択の判断を同じ状態変更処理に置ける。
- `crates/pty/src/linux/owned.rs` は子プロセスで `setsid` を使う。新しいバックグラウンドサーバーの入口でも、新しいプロセスがTokioを起動する前に同じOS操作を使える。

## 設計への申し送り

状態ディレクトリのロックと、空の状態に最初のPTYを置く操作の両方に同時起動の境界が必要。初回のトークンを受け取るのは実際に起動した端末だけとし、別セッション化した子の寿命を外側のTTYから独立させる。既存のRustの状態・認証・入力処理を使う。

固定ソースのコミットは `176b20258b2082fa92b70abebc07e08e3023caef`。現在のRustは `runtime/panes/hub.rs::Actor::new` が保存済みの端末に未実行のslotを用意し、`Operation::Start` が同じpane IDで新しいrunを起こす。Rust版に保存したタブを開き直すときは、選ばれたタブの未実行の端末に既存の起動経路を使える。そのサーバーですでに実行した端末と区別できる。
