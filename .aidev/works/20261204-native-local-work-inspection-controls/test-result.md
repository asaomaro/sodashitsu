# 検証記録: 通常CLI/TUIの規約・スキル参照

## 実装前の基線（新入口の受入ではない）

通常HTTPの既存参照は配布sodaと実session/WS/PJ・私有資料・通常再起動でPASS。新CLI/TUIはまだ実装していない。source1885件SHA/mode前後一致、旧TS/実state/実資格/稼働サービス不変更。

```text
$ smoke_work_inspection.py FIXED_SODA
native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown

```

## 失敗の証跡

この基線では失敗していない。

## 未検証の穴

新しい通常CLI/TUI、原文と表示・結果採用/取消、実TTY/通常CLI・負対照/復元・正式外部smoke/cross/fresh最終は後工程で行う。実アカウント・新しいSSH参照・非Linuxは対象外。

## design中の基線追加（新入口の受入ではない）

Source stampを使う候補設計について、読み取り一時WSがそれ自体でSourceを進めないことを実配布で3回確認した。根拠の私有probeとSHAをevidenceへ保存。

```text
actual pre/post Source stamps around transient state_read WS: [[3, 3], [3, 3], [3, 3]]
native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown

```
