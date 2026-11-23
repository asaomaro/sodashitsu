# タスク · 管理RPC比較

## 実装方針

通常WSに直接つなぐ経路、意味を確認する時刻計測、固定実行を分ける。T1とT2はプロトコルと比較条件の境界として独立点検する。

## 作業順序と依存関係

T1で既存の両版の観測アダプターに採取接続を加え、T2で操作と相関・比較を組む。T3で同じ固定環境の全標本を記録する。

## リスク / 留意点

状態の取得と端末画面の取得の意味を区別する。Nodeのhelloは初回に種別を固定する。接続と生のトポロジーが同じことを実機で確認し、状態変化や失敗を記録する。

## タスク

- [x] T1: 通常認証の追加管理WSを両版の実TUIと合わせ、直結と実端点を検証する。
      対象: `tools/perf/linux_node_idle.py`、`tools/perf/linux_tab_idle.py`、`tools/perf/linux_direct_viewer.py` / Research A1–A3
      依存: なし
      AC: AC1, AC3
- [x] T2: 一件ずつ相関する構成取得の測定、構造の照合、固定manifestと比較を実装する。
      対象: `tools/perf/linux_paired_idle.py::run` と管理RPC採取器 / Research A1–A3
      依存: T1
      AC: AC1, AC2, AC3
- [x] T3: 両版6条件の短縮と正式測定を実行し、全生値と予算を記録する。
      対象: `fixtures/perf/conditions.json` と親T11.02 / Research A3
      依存: T2
      AC: AC1, AC2, AC3
