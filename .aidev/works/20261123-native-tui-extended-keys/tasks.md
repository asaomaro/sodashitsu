# タスク · Linux TUIの拡張形式のキー入力

T1とT2は入力解釈と送信先の状態を扱うため個別に独立点検する。T3は横断点検に含める。

- [x] T1 · 拡張形式を認識して通常のVT入力へ正規化する。
      対象: `crates/tui/src/input.rs` のCSI分類、 `crates/tui/src/input/` の変換と単体検証。
      依存: なし
      AC: AC1, AC2, AC3
      両形式、値の範囲、配列境界、UTF-8とVT、レポート・不正列、それぞれの分割読み込みを照合する。

- [ ] T2 · 既存のペイン選択・終了・画像貼り付けを同じ入力へつなぐ。
      対象: `crates/tui/src/input.rs::route_key`、 `crates/tui/src/interactive.rs` の通常の入力利用と試験。
      依存: T1
      AC: AC1, AC2, AC3
      追加の修飾がローカル操作に化けず、表示確定と切替、再接続の入力境界を保つ。

- [ ] T3 · 実際の端末の両キー形式と既存操作を検証する。
      対象: `scripts/smoke_terminal*`、`scripts/smoke`、`docs/tui.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      隔離XTermと実PTYで２形式、複数ペインでの選択、通常入力と貼り付け・画像の順、切替後の同じrunへの入力、復元を観測する。
