# タスク · サーバー内のWebプレビューヘルパー管理接続

現在の通常管理WSが所有する表示を確認し、共通の管理処理へ結線してから、実上流の経路と回収を検証する。T1からT3は所有、プロトコル、回収に関わるため個別点検する。T4は試験と受入記録のため横断点検に含める。

- [x] T1 · 自動ヘルパーの起点で表示の所有と現行runを確認する。
      対象: `crates/server/src/runtime/panes/{mod.rs,hub.rs,preview.rs}` の現在表示一覧と `apply_helper`、`tests/preview_helper_ws.rs`、`runtime/{lifecycle.rs,ws/preview.rs}` の接続照合と呼出し / 調査 R2、R3
      依存: なし
      AC: AC1, AC2
      実ログインとWSが取得した現在表示を所有接続と照合し、現行のTarget・Origin・停止を扱える内部参照にする。同じログインの別WS、別ログイン、閉じた元WS、表示許可だけを取り消したWS、他のWSに発行した現在UUID、停止前runのUUIDで確認する。最初の所有照合で拒否する場合と、照合後・attachの手前で元WSやrunを失効させる場合を分け、両方で新規割当て0件を確認する。所有照合の成功だけでも割当ては0件。自動経路のattachを初回照合の同一所有者とrunに限定し、通常CLIの別ログインからの既存attachを保つ。
- [x] T2 · 現行のプレビューディスパッチを内部の管理接続でも実行する。
      対象: `runtime/ws/{preview.rs,preview/local.rs,publication.rs}`、`runtime/panes/preview.rs`、`tests/preview_managed_local.rs`、プレビューの `wire::Limits`、`crates/management-client` と `crates/preview-helper` の `Rpc` 契約と依存設定 / 調査 R1、R2
      依存: T1
      AC: AC2, AC3
      通常WSと共有する型、上限、作業ゲート、保護された成功の公開を使う。内部接続で閉じた操作以外を指定できない。開始期限の等号はキュー0件。開始後は応答期限を独立に適用し、確定した容量・失効の扱いを保持する。応答待ちの取消・期限・結果不明で後続を受け付けない。T2の試験はT1の現行表示と同じログインに紐付く専用 `ClientLease` をfixtureから登録して使う。共有処理の公開直前で元runと接続を失効させて結果の引渡し0件、既存の実アプリWebSocketへの書込み後に応答を失わせて受信1件を観測する。T3の結線後には、同じ管理操作を入口から実行して初回準備通知と処理の寿命を照合する。
- [x] T3 · 現在のログインに閉じたサーバー内の呼出し元を実装する。
      対象: `runtime/ws/preview/{managed,local}.rs` のサーバー内接続・入口、`runtime/{caller,lifecycle,transport}.rs` と `panes/preview.rs`、`tests/preview_managed_local.rs`、`crates/preview-helper` の試験停止点とCargo設定 / 調査 R2
      依存: T1, T2
      AC: AC1, AC2, AC3
      認証済みの通常操作元と、専用のロジック接続と、run終了まで枠を保持する外側を結ぶ。元接続とrunの公開ガード内で初回準備通知を一回だけ確定する。停止と権限失効後は専用接続が追加の操作を受けず、停止元・別WS・別表示を巻き込まない。runtime停止開始後の新規登録を拒否する。既存のgatewayの閉鎖を保留し、まだ管理登録枠が残ることと、物理待受を終えた後に枠が返ることを別々に観測する。
- [x] T4 · 実サーバーと実上流への結合を受け入れる。
      対象: `runtime/panes/tests/preview_managed_local{,_e2e}.rs` の隔離したfixture、`scripts/smoke`、受入記録 / 調査 R3
      依存: T3
      AC: AC1, AC2, AC3
      現行UUIDの一致と共有ヘルパーのSSE・アプリWSを実ソケットで確認する。先行の利用プロセスとペイン、資格ファイル、TCP管理待受を起動前後で比較する。新規のループバック転送待受1件を管理待受と区別する。元WSの閉鎖、ログアウト、run失効、サーバー停止の各回で、ブラウザーが同じポートへの再接続拒否、アプリが両上流のEOF、管理側が `run` と論理IDの終了を観測する。元WSだけの閉鎖では現行の別表示・端末が続く。外部の同一コミットで `./scripts/smoke --preview-managed-local` を起動する。新しいスモークでは実サーバーの内部接続試験を先に流し、既存 `--preview-helper-core` で配布CLI、実Chromium、OpenSSHも起動する。
