# 調査 · Linux TUIの複数ペインの再接続

- 固定TypeScript版 `176b2025` の `packages/client-core/src/net/Connection.ts:466` は切断時に保留中の応答を拒否し、認証の失効と明示的な終了時は復帰しない。復帰待ちを即座に表示し、同ファイルの `verifySessionThenScheduleReconnect` と `scheduleReconnect` が認証確認と上限付きの待ち時間を担当する。
- Rust単一ペインの `crates/tui/src/view.rs::TerminalSession::reconnect` は同じペイン・runを信頼した接続先で開き直す。1/2/4秒の間隔と全体12秒の期限、同じシグナル・キーボードによる終了を既に持つ。 `Interactive::begin_switch` と `Interactive::ready` が入力の再開境界を持つ。
- `crates/tui/src/connection/tab.rs::Endpoint::open_tab` は認証済み管理WSでタブの状態を取得し、表示対象のrunを確かめる。fresh connectionから購読はまだ発行されない。 `TabSelection` の比較にはworkspace、タブ、レイアウト、ズーム、端末ペイン集合が入り、共有フォーカスは別フィールド。 `TabConnection::send_control` は購読と確定要求を80ms間隔で順に送る。
- `crates/tui/src/view/tab.rs::Viewer::present` では投影を描き、カーソルを含む書込みとACKを待つ。初回描画済みであっても更新投影が未ACKの場合がある。 `Viewer::write` は書込み中に届いた管理WSイベントを一件保留する。
- `crates/tui/src/interactive.rs::Interactive::input_idle` はキュー・作業・部分デコードを評価する。 `crates/tui/src/tty.rs::Terminal::pending_input` はRustがまだ読んでいない外側PTYの入力の境界を取れる。読み取り専用は通常の文字を転送しない。
- `scripts/smoke_terminal_reconnect.py::ReconnectTap` は隔離した実管理WSを切って、新しいHTTPのrun照会を止められる。 `scripts/smoke_terminal_tab.py` は実1・9・32ペインと座標を検証できる。 `scripts/smoke_terminal_tab_cursor.py` は実外側の書き込みを止めて同じ投影のACKが保留される条件を再現できる。

## 設計への申し送り

新WSの購読前に旧タブの構造と全表示対象のrunを照合できる。32ペインでは購読・確定の間隔だけで約5.1秒かかる。12秒の接続期限と独立した再投影期限が必要。最初に選択ペインが描画された時点と全ペインの復帰が確定した時点は異なる。
