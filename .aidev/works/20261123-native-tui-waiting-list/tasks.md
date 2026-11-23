# タスク · Linux端末で入力待ちの行を開く

## 実装方針

フォーカス操作の待機照合を先に作る。同じ管理接続の通知・ラベルを一覧へ渡し、現在のタブから移る操作を結線する。共有の状態変更を伴わずに実PTYで検証できる一つのworkとし、T1〜T3を個別に独立点検する。

## 作業順序と依存関係

下の依存関係に従う。

## リスク / 留意点

- 列挙とフォーカスの間で待機やrunが失効する。現在の通知をサーバーで確かめ、入力を開放するのは新しい投影と保存の後にする。
- 背後の描画を保留したままACKを待たせない。既存の画面休止と復帰を使う。
- ラベル変更や行の並べ直しで保留キーや古いフォーカスを別の行に結び付けない。

## タスク

- [x] T1: ローカルの描画済みフォーカスへ現在の待機通知の照合を加え、古い待機とrunを拒否する。
      対象: `crates/protocol/src/local_tui.rs::TabFocus`、`crates/server/src/runtime/panes/hub.rs::edit_displayed_terminal_tab` / research A3, A4
      依存: なし
      AC: AC2, AC3
- [x] T2: 管理WSの待機snapshotと現在の表示名、選んだペインへ移る接続準備を作る。
      対象: `crates/tui/src/connection/tab/waiting.rs::Waiting`、`crates/tui/src/connection/tab.rs::Endpoint::open_tab` / research A2, A3
      依存: T1
      AC: AC1, AC2
- [x] T3: 外側TTYの一覧、選択、既存の描画の休止・復帰と、同じrunへのフォーカスを結線する。
      対象: `crates/tui/src/view/tab.rs::show_question`、`crates/tui/src/input.rs`、`crates/tui/src/interactive.rs` / research A1, A5
      依存: T2
      AC: AC1, AC2, AC3
- [x] T4: 実CLIの入力待ち報告、実TTYでの移動と失効、対応する端末手順を確認する。
      対象: `scripts/smoke_terminal_waiting_notices.py`、`docs/tui.md` / research A1, A5
      依存: T3
      AC: AC1, AC2, AC3
