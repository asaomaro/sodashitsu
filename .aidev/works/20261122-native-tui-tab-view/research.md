# 調査 · Linux端末のタブ内複数ペイン表示

## 調査の問い

旧TUIの分割比率、表示対象と購読の関係、Rustのタブと投影ACKの通常経路を特定する。

## 判明した事実

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/layout/computeLayout.ts::splitSize` は、比率から整数の境界を丸め、両側の端末に残る寸法を確かめてツリーに沿って右または下に分割する。 `TuiApp::visiblePanes` と `commitView` が同じタブの可視ペインを一つのビューに結び付ける。
- Rust `crates/domain/src/model.rs::Tab` と `Layout` は厳密な現行の分割、ズームと端末・アプリ種別を既に持つ。 `SessionDocument` を通した入力にだけ正当なタブ・レイアウトがある。
- `crates/server/src/runtime/ws.rs::Method::PaneSubscribe` は一管理接続に最大64ペインを許す。`PaneConfirm` が現行の対象とフレーム位置を照合する。サーバーは一管理接続に未ACKの投影を一つだけ送り、ACKを3秒待つ。同実装と `sodashitsu_protocol::MANAGEMENT_REQUESTS_PER_SECOND` では通常の管理要求の上限は毎秒20件。 `web/src/client.ts::control` は普通の制御要求を80ミリ秒隔てる。
- `crates/tui/src/connection.rs::Endpoint::current_run` が通常認証のstatusから現行runを読む。同様に `read_text`、`response` と `load_state` が現在の管理WSの形式を処理する。 `crates/tui/src/projection.rs::Projection` は対象ごとの入力・投影を検証し、描画可能な確定スナップショットを提供する。
- `crates/tui/src/screen.rs::paint` はセル・幅・スタイル・カーソルを出力する。 `crates/tui/src/view.rs::run` と `tty.rs::Terminal::restore` で外側端末の終了と復元を共有できる。
- `fixtures/perf/conditions.json` の正式な採取は1・9・32ペインの条件を持つ。複数描画が動くことと、性能予算を測って合格することは別の検証である。

## 実装アンカー

`crates/tui/src/connection.rs` と `projection.rs` の既存RPC、`screen.rs` の行描画、`view.rs` のTTYライフサイクル、`crates/server/src/bin/soda.rs::terminal_viewer` のCLI入口。使う管理接続は一つとし、ペインを描くごとの接続やデーモンは不要である。

## 設計への申し送り

既存のレンダラーに領域を渡して同じセル幅と描画規則を使う。初回の対象の照合と以後の失効を分ける。表示サイズ変更は読取り専用のままにする。
