# タスク · 端末出力のCPU時間

## 実装方針

固定プロファイルのTUIデコードと行表、サーバーの行キャッシュを独立した変更に分ける。プロトコルと保存済み表示の不変条件を確認するためT1〜T4をそれぞれ独立点検する。

## 作業順序と依存関係

最初にTUIのデコード、次にその行表を置き換える。サーバーのキャッシュはTUIの変更とは独立。短縮試験で残ったTUIのキー割当をT4で減らし、すべての変更を集め、Rustと固定Nodeを同じ端末出力条件で測る。

## リスク / 留意点

既存のJSONフィールドの拒否と、完全な更新後にだけ新表示を公開する境界を保つ。行を参照する観測側が古いデータを読み終わる前に破壊しない。バッファの履歴の入替や行幅変更で異なるスタンプを再利用しない。

## タスク

- [x] T1: イベント型の判別と構造体の直接decodeによりTUIの一時割当を減らす。
      対象: `crates/tui/src/projection.rs::Projection::apply` / Research A3
      依存: なし
      AC: AC1, AC2
- [x] T2: TUIの受信と確定で一つの行表を組み立て、既存の検証と原子的公開を保つ。
      対象: `crates/tui/src/projection.rs::Projection::{begin,rows,commit}` / Research A3
      依存: T1
      AC: AC1, AC2
- [x] T3: サーバーの行表を同じ行スタンプで再利用し、失効した行を解放する。
      対象: `crates/terminal/src/render.rs::RenderCache::{capture,buffer}` / Research A2
      依存: なし
      AC: AC1, AC2
- [x] T4: Rustで生成される通常の行キーの割当を除き、その他の受理済み文字列の同一性と上限を保つ。
      対象: `crates/tui/src/projection.rs::Buffer` と行の表、`third_party/alacritty_terminal/src/grid/row.rs::RowStamp::token` / Research A4
      依存: T2
      AC: AC1, AC2
- [ ] T5: 固定成果物の実PTY回帰と固定WSL2直結の負荷を比較する。
      対象: `tools/perf/linux_paired_idle.py::run` / Research A1
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3
