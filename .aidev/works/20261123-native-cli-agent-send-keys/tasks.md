# タスク · ローカルのエージェントへ現在のキーを送る

- [x] T1。共有プロトコルにキー列の要求と結果を定義し、固定TypeScriptの名・別名・1文字・修飾と標準／アプリケーションカーソルの符号を実装する。1〜256の数・一括検証・UUID・最大サイズ・不正な形・結果を試験する。既存プロトコルに影響するため独立点検対象。
      対象 `crates/protocol/src/{agent_keys,lib}.rs` とその試験、 `crates/management-client/src/lib.rs` の方式と入出力の上限。[固定版のキー規則](research.md#a1-固定cliとキーの規則)。`cargo test --locked -p sodashitsu-protocol --features json agent_keys` と `cargo check --locked -p sodashitsu-management-client`。
      依存: なし
      AC: AC2, AC3
- [x] T2。通常WSから最大一件を受け、既存の有界観測・ペインの実行・実PTYの所有者を結線する。現在のinstance・物理接続と資格・run・実イメージを物理writeまで確認し、表示を変えない未読のカーソル制御も拒む。期限切れと切断で同じ保留枠だけを終え、通常の端末入力を維持する。同じWSで期限切れ後に次の要求を受け、旧結果を後から解放しても新しい枠を消さず、旧要求の実入力が始まらないことを確認する。普通の状態と承認待ち、送出前の旧run・旧instance・接続と資格、消費前のモード制御と未読の同期、認証なしと他機器、完全・部分・未書込み・不明を実PTY・WSと既存の追跡結果の試験で確認する。独立点検対象。
      対象 `crates/server/src/runtime/{ws,panes}.rs` に相当する通常管理方式、 `runtime/panes/{mod,hub,owner}.rs` とキー入力の実装、 `runtime/panes/owner/observation.rs`、必要な試験用のPTY制御。 [既存の所有と未読出力](research.md#a3-ptyの所有と実書込みの境界)。`cargo test --locked -p sodashitsu-server --lib agent_keys` と `cargo test --locked -p sodashitsu-pty --features process --lib output_stamp` 及び関連の通常端末試験。
      依存: T1
      AC: AC1, AC2, AC3
- [x] T3。配布CLIが現在の端末の完全UUIDと4文字以上の接頭辞を解決し、通常HTTP観測でinstanceを固定し、同じ通常WSで一回送る。自己指定と曖昧・停止・未送信を先に扱い、送信の試行後の応答喪失や部分で再送せず、既存のJSONと終了コードに結線する。入力の境界は独立点検対象。
      対象 `crates/sodactl/src/{agent_keys,agent_read,graph_reads,main,pane_invocation}.rs` の既存実装に必要な範囲、利用者向け手順。[通常観測と管理CLI](research.md#a2-通常接続と現在の対象)。`cargo test --locked -p sodactl agent_keys`。
      依存: T1, T2
      AC: AC1, AC2, AC3
- [ ] T4。固定の配布RustサーバーとCLIから隔離Linux実PTYへ送り、標準／アプリケーションモードの正確なバイト列、承認待ち、通常入力とフォーカス、完全・一意／曖昧な接頭辞、自己指定、後半の未知のキーの無入力、資格の失効と結果・終了コードを確認する。送信試行前の切断と、試行後の応答喪失を別に観測する。部分書込みで受け取った実PTYの先頭バイト、部分・結果不明の標準出力が空で再送がないことも確認する。同じ実行ファイルが通常管理と呼出し元ソケットの経路を区別すること、物理資格または事前検証を外すと該当試験が落ちることを確認する。
      対象 `scripts/{smoke_cli_agent_keys.py,smoke}` の配布CLI隔離実機試験。 [固定版の実PTY](research.md#a1-固定cliとキーの規則)。別作業ツリーの固定コミットから `cargo build --locked --release -p sodashitsu-server --bin soda -p sodactl --bin sodactl` で配布ファイルを生成し、`python3 scripts/smoke_cli_agent_keys.py /absolute/path/to/soda /absolute/path/to/sodactl` を外部作業ツリーの `aidev smoke` で行う。差分全体を独立最終レビューする。
      依存: T2, T3
      AC: AC1, AC2, AC3
