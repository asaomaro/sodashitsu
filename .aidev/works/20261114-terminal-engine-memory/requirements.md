# 要件: 端末エンジンの早期メモリ比較

## 背景 / 課題
利用者はRust化による軽量化を求め、全taskをaidev/autonomous・taskごとlocal commit・最後だけpushとしている。親20261114-rust-migration T3/AC13の採用判断を早期に裏付ける。query/metadataは08b220dで段階受入済み。現在Cellサイズ等は把握しているが、実PSSは未測定であり、サイズだけから削減を判断できない。charterなし。

## 目的 / ゴール
同じ寸法と実際の履歴保持量における新旧エンジンのメモリ傾向が再現でき、live/ANSI/PTYを進める前に採用上の問題を事実で判断できる状態。

## ユーザーストーリー
- US1: 利用者として、多数のエージェント端末でメモリが増えすぎる問題を早く知りたい。完成後の大幅な設計変更を避けたいから。（AC1, AC2, AC3）
- US2: 保守者として、比較の条件と対象プロセスを追跡したい。Node/compilerの混入や論理予算をRSSと誤認して判断しないため。（AC1, AC2, AC4）

## スコープ
### 対象
- frozen原典エンジンと現在Rust有限Sessionの隔離比較。1/9/32端末、132列43行、scrollback5000、空/履歴充填の実保持量を確認する。
- 実PSS/RSS、工程/入力/成果物hash/OS/runtime等の条件とraw recordを保存する。繰返し・プロセスの準備と終了・計測失敗を明示する。
- 結果に基づく採用上のリスクと次の実装方針を台帳へ記録。問題があれば後続workの設計へ進む。
### 対象外
- 完成server+TUI/desktop/Node拡張/Pythonを含む正式性能合否、OS横断/長時間安定性/全ANSI互換、稼働中環境の計測や切替。
- このworkでterminalの内部表現・機能・既存の互換要件を変更すること。

## 機能要件
- F1: 原典と候補の比較対象・文字幅profile・入力と実際の保持行数が分かる。
- F2: 測定対象へ調査用compiler/AST/source mapを読み込まず、親の測定器と対象エンジンを区別する。
- F3: 空状態とhistory5000行の1/9/32個のプロセスPSS/RSSを反復記録し、失敗・不足条件は合格としない。
- F4: 正式製品性能と混同せず、結果を次の採用/最適化方針へ結び付ける。

## 非機能要件 / 制約
稼働server/pane/PTY/元repo/stateは不変更。原典HEAD176b20258b2082fa92b70abebc07e08e3023caef、一次照合はrootのみ。短時間の隔離子processだけを明示的に作り終了する。全体同時メモリを事前確認し逐次実行する。full/autonomous、上流独立点検/重要taskcheck/cross/最終別context review、local task commit。Node拡張/Python/Vue維持に変更なし。

## 完了条件 (受け入れ基準)
- [ ] AC1: 新旧エンジン/原典HEADとhash/入力/環境/実保持行数/測定対象が記録され、再実行可能である。
- [ ] AC2: 空と5000履歴、1/9/32端末の新旧PSS/RSSが反復raw記録され、統計と失敗の扱いが追える。
- [ ] AC3: 実測に基づくリスクと次方針が示され、正式性能の合否や削減率を未測定範囲へ拡張していない。
- [ ] AC4: 起動/終了/境界の適切な検証・独立点検/最終review・taskごとlocal commitを通過し、親T3を未完了で次workへ進む。

## 未確定事項 / 調査
既存sample_linux.pyの再利用、原典Mirror/Replicaの最小生成、履歴充填・Rust有限journalのメモリ寄与、PSS反復の時間、cgroup配置、Rustrelease artifactの隔離をresearchで確定する。実測前のCellサイズだけの予測は採用判断に使わない。
