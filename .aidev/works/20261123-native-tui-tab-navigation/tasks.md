# タスク · Linux端末で同じワークスペースのタブへ移る

- [x] T1 · 現在のワークスペースから相対タブを解決し、既存管理接続を開く。
      対象: `crates/tui/src/connection.rs`、`connection/tab.rs`、`navigation.rs`。
      依存: なし
      AC: AC1, AC2, AC3
      既存の `state_read` とrun購読を再利用し、フォーカスを既存の操作で保存する。独立点検。

- [x] T2 · 通常端末版の無修飾の移動キーを入力から分ける。
      対象: `crates/tui/src/input.rs`、`interactive.rs` と単体テスト。
      依存: T1
      AC: AC1, AC2, AC3
      番号、前後、拡張入力、貼り付け、無効な入口を扱う。独立点検。

- [x] T3 · 旧入力を止め、確定・描画・ACK・フォーカス保存を新しい接続に結線する。
      対象: `crates/tui/src/view.rs`、`view/tab.rs`、`crates/server/src/bin/soda/launch.rs`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      保留入力と画像の扱い、準備失敗・有効期限・終了で正しく復元する。独立点検。

- [x] T4 · 実PTYで移動、復元、入力の境界を観測する。
      対象: `scripts/smoke`、新しい端末試験、`docs/tui.md`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      現在の画面を観測してユーザー操作を確かめる。全体点検に含める。

- [x] T5 · フォーカス保存時に描画した配置とrunを照合する。
      対象: `crates/domain/src/model.rs`、`crates/protocol/src/local_tui.rs`、`crates/server/src/runtime/{http.rs,panes/hub.rs}`、`crates/tui/src/connection/`。
      依存: T1, T3
      AC: AC2, AC3
      独立レビューで判明した競合を修正する。実際のズームと別runを検証し、変更があればフォーカスを書き込まない。独立点検。

## テスト方針

スナップショット順序、キーデコード、切替状態をRustで確認し、実PTYで切替先の確認と描画・ACKを個別に止めて入力先を観測する。フォーカス保存は管理APIと通常起動の両方から確認する。既存の固定タブ操作も同じリリースで起動して確かめる。
