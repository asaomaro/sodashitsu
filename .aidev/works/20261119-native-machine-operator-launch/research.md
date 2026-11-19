# 調査 — 別マシンの拡張が依頼した担当の起動

## 既存実装のアンカー

- `crates/server/src/runtime/machines/proxy/operator.rs` の `Relay::operator` は、Aの現在のScopeと物理connection、同じ通常ログインとWebSocketを引受と照合に要求する。失敗を送信前・既知の拒否・不明に区別する。 `crates/server/src/runtime/machines/scope.rs::Pin` は、接続世代、Bの実行中サーバー、物理接続、ポリシーを保持する。
- `crates/server/src/runtime/tasks/operator/machine.rs` のBの一件の引受は、受理した `Instruction` と照合値を一回移す。同じrealmの再接続は別のActorとして扱う。現在性の照合は、拡張の資格と物理プロジェクトも検査する。
- `crates/server/src/runtime/operator_requests/launch.rs::LaunchJob` は、Aの通常WebSocket、保存前・PTY準備と起動前の再照合、2枠と期限、結果、待機終了後の所有を持つ。 `crates/server/src/runtime/panes/operator_jobs.rs::execute` は、予約・保存・確定・実PTY・公開を一つの所有の下で行う。現在のローカル起動のプロジェクト準備は、この部分から分離できる。
- `crates/tasks/src/file.rs::InitialLaunch` は現在の固定CLIの解決、名前とFDが同じ作業ディレクトリ、OS起動時の再照合を持つ。 `crates/tasks/src/kind.rs::Kind::initial_args` は、空・NUL・長さを検査し、固定文ではじめる一個の指示引数を組む。AではBのプロジェクトで直接操作できないため、A向けの固定文を使う。
- `crates/persist/src/file.rs` の `ParentDir` に、現在の私用親を確認し、所有の異なるものやsymlinkを拒否する子ディレクトリ初期化がある。Aの状態ディレクトリのロックと既存の持続的な状態保存も利用できる。

## 元の製品での操作

Node版の `packages/server/src/work/WorkAgentLauncher.ts::launch` はAの非公開の状態領域にプロジェクト用と実行用のディレクトリを作り、BのPJをAのcwdにしていない。担当には別途 `remote_work` と `ask_user` を用意する。Rust版のこの工程は、Aの通常ログインからの承認、Bの当初の本文、Aの実PTYを接続し、Bの作業ツールや追加指示の開放を後続へ渡す。
