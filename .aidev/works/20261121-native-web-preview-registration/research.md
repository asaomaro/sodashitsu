# 調査 · 開発Webアプリのプレビュー候補

## 調査の問い

- 固定版は候補の登録・停止時、どの所属、入力、世代と上限を扱うか。
- Rust版では実行先の通常ログインとペインソケットをどこで同じ現在runに結べるか。
- 登録時に確認できる管理ポートと、実際に転送を開くときの確認はどこにあるか。

## 判明した事実

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/preview/PreviewService.ts:28–51` はpaneからworkspaceを解決し、管理portと同名を認める条件を検査する。新規は1ペイン8件・1台32件。同名は文字列の一致で、選んで置換するとIDを保持して新しい世代になる。停止すると状態と世代が変わり、削除は行を消す。 `packages/protocol/src/preview.ts:27,51` が前後空白を落とした1〜80 UTF-16単位の名前と1〜65535の整数を定義し、 `PreviewService.test.ts:16–23` が同名、置換、管理portのfixtureを持つ。
- 同版の `packages/server/src/composeServer.ts:588–604` は実際にlistenした自身のportと同版のsession rootが列挙するportを管理portとする。公開WSメソッドは `packages/server/src/surface/methods/preview.ts::registerPreviewMethods`。ペインソケットでは同一ファイルの `paneOps` に許された操作だけ置き、資格からpaneを採る。 `packages/cli/src/commands/preview.ts:25–58` はペイン内と通常ログインの扱いを分ける。
- 同版の `PreviewService.ts:13–27,54–88` と `.aidev/works/20261017-remote-web-preview/design.md:21–43` で登録、viewerの許可、helper、ストリームの役割を確認した。候補登録は値の保持で、BのアプリへのTCP接続は後続の表示操作。管理portは後続の各開始でも検査する。今回は候補と停止・削除が対象。
- Rust版の `crates/protocol/src/pane_invocation.rs::Request` はカーネルで認証されるローカルソケットの対象をpaneとrunに固定する。 `crates/server/src/runtime/pane_invocation.rs::serve` はOSユーザーと入力を検査し、固定の操作だけを渡す。 `runtime/panes/hub.rs::State::invoke/invocation_slot` は現在のrun、pane、資格を確かめる。 `panes/hub.rs::Slot` は現在のrunを保持し、既存のstop/start/removeの所有者と同じ場所で候補の寿命を扱える。
- Rust版の `crates/server/src/runtime/mod.rs::Server` は実際の `listener.local_addr()` を取得してから `panes::Hub::start` とTLSのアクセス制御を組み立てる。この値から自身の管理portを確定できる。現行のRustサーバーに固定版と同じsession rootの全サーバー列挙は見つからなかった。調査範囲は `crates/server/src/{runtime,bin}`、`crates/sodactl/src` のsession・endpoint・portの利用箇所。ほかの管理portを得られる範囲と再照合は設計で明記する。
- 機器接続のWSは `crates/server/src/runtime/bridge/dispatch.rs::path_allowed` と操作役割で、選択した現在のTerminalClientを `/api/v1/ws` に結ぶ。通常WSの入場側は同runtime `ws`、実行場所の所有者は `panes::Hub`。 `scripts/smoke_agent_conversation.py::open_scope` と `scripts/smoke_agent_history.py::observe_retired_scope` に実SSHを結び直すfixtureがある。

## 影響範囲とリスク

候補を現在runに保有させ、通常WSとペイン資格を同じ状態へ送る。最大32件の揮発状態、CLIの現在入出力、選択した機器scopeを扱う。ポートの登録結果からブラウザ側の表示や動作は確定しない。実機能の試験は隔離したループバックの受け口に接続が発生しないことと、既存機器の認証・切断の範囲で行える。

## 実装アンカー

- A1 · `crates/protocol/src/pane_invocation.rs::Request/Operation/Reply`、`crates/sodactl/src/pane_invocation.rs`。
- A2 · `crates/server/src/runtime/panes/hub.rs::Slot/invoke/invocation_slot`、`panes/mod.rs::Hub::call`。
- A3 · `crates/server/src/runtime/mod.rs::Server` のbind済みaddress、 `runtime/ws` と `runtime/bridge/dispatch.rs::path_allowed`。
- A4 · `scripts/smoke_pane_invocation.py`、 `scripts/smoke_agent_conversation.py::open_scope`、 `scripts/smoke_agent_history.py::observe_retired_scope`。

## 設計への申し送り

現行のペイン所有者の一回の命令で現在runを確認し、登録の置換・停止・削除を確定する。起動・停止と容量回収も同じ所有者の状態に沿わせる。グローバル探索やポート接続で候補を推測しない。
