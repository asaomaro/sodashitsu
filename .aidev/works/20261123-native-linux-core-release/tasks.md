# タスク · Linuxで基盤の起動と通常更新

## 実装方針

Cargo成果物の選別と利用手順、展開先からの実行検証を独立した差分にする。成果物の選別と状態の検証のT1とT2に独立点検を掛け、最後に全体を確認する。

## 作業順序と依存関係

T1で小さな配布物と利用手順を作る。T2で隔離状態と固定した配布物から実行する。T3で実アーカイブの出所を固定し受け入れの生値を記録する。

## リスク / 留意点

実際に使ったバイナリのhash、通常起動の末尾、ポートの握り手、正常・異常停止の区別、端末からの出力を照合する。状態スキーマと既存データを変更する経路を追加しない。

## タスク

- [x] T1: 現在のGNU Linuxバイナリ2本をアーカイブにする経路と利用手順を実装する。
      対象: `scripts/package-linux.py`、`docs/linux-release.md` / Research A1–A3
      依存: なし
      AC: AC1
- [x] T2: 展開先からの起動・再起動、異版切替、起動失敗と復旧の実試験を実装する。
      対象: `scripts/smoke_linux_release.py`、`scripts/smoke_terminal_default_launch.py` / Research A2
      依存: T1
      AC: AC2, AC3
- [x] T3: 2つの固定成果物で手順を通し、依存・実機条件と結果を親に記録する。
      対象: `.aidev/works/20261115-native-sodashitsu/tasks.md` / Research A1–A3
      依存: T1, T2
      AC: AC1, AC2, AC3
