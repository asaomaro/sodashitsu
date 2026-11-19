# 検証記録 — 予約と実行履歴のRust基盤

## 開発中の確認

定義・UTC時刻の5件、現在文書と実行状態の11件、保存と復元を含む最終15件が通過した。配布プロファイルの同じ15件も通過した。

## 失敗の証跡

実行中を項目なしの列挙値にすると、その種別の保存JSONに未知の出力欄があってもデシリアライザーが受理した。余分欄のない形を明示し、同じ試験が不正な欄を拒否した。[負対照の実出力](negative-running-fields.log)

## 基準ごとの判定

- AC1 定義、完全UUID、UTF-8、UTC時刻、時刻・文字・入力の上限、不正な型と欄を確認した。
- AC2 新規・変更・削除、予定の並び、無効化、手動と自動、変更前の状態を維持できることを確認した。
- AC3 同一予約の二重開始、全体4件、登録128件、履歴500件と出力、8MiBの範囲、実行中を守る回収を確認した。
- AC4 完了に実行IDと当時の動作が必要。送信・終了コード・中断を確認した。再起動で実行を中断し、過ぎた間隔だけ次へ進める。
- AC5 現行JSONの往復と破損の拒否、試験で未保存の実行計画を破棄できることを確認した。

## 未検証の範囲

サーバーの実ファイルによる書込み・公開、認証からの操作、実プロセス・PTYの実行と終了、Web・TUIの画面は後続。コアの状態と現在の契約を確認した。

## 起動確認

製品 f61183c の隔離worktreeと専用HOMEで、配布用のコア試験15件が通過した。現行文書の読取りと実行計画を確認するライブラリーのsmokeである。恒久のsmoke設定50件を同じバイト列に戻し、隔離worktreeに追跡差分がないことを確認した。[実出力](external-schedule-core-r1.log) [検証情報](external-schedule-core-r1.json)

```text
smoke: 20261119-native-schedule-core
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --schedule-core
smoke: pass (exit 0)
```

## 最終レビュー後の修正

T5では、現行の名前付きオブジェクトの代わりに位置配列を送った場合を拒否した。文字列の保持は実際の上限に収めた。履歴がない文書で、時刻が長くなる分と中断状態に必要な分を登録・読取り時に確保した。8MiBぎりぎりで同じ文書を復元すると容量不足になるケースを、8MiBより3,000バイト小さい正規文書と、8MiBになる追加要求とで検証した。修正前の5件が対象の理由で失敗し、修正後は20件が通過した。[負対照の実出力](negative-schedule-review-r1.log)

製品 bc22e2e の隔離worktreeと専用HOMEの配布プロファイルで、修正を含む全20件が成功した。恒久のsmoke設定50件を復元し、隔離worktreeに追跡差分なし。[実出力](external-schedule-core-r2.log) [検証情報](external-schedule-core-r2.json)

```text
smoke: 20261119-native-schedule-core
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --schedule-core
smoke: pass (exit 0)
```

T6では公開Serde経路で定義の重複を拒否する。公開parseの厳密な形状を保ち、定義のlabel、内部のkind、対象IDの二重指定を直接確認した。修正前はlabelの重複を受理し、修正後は21件が通過した。[負対照の実出力](negative-schedule-serde-duplicate.log)

製品 2c4986a の隔離worktreeと専用HOMEで、配布プロファイルの全21件が成功した。恒久のsmoke設定50件を復元し、追跡差分はなかった。[実出力](external-schedule-core.log) [検証情報](external-schedule-core.json)

```text
smoke: 20261119-native-schedule-core
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --schedule-core
smoke: pass (exit 0)
```
