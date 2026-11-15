# 要件: 未使用の旧拡張実装とoracle撤去

## 背景 / 課題
利用者は初回移行だけでなく互換処理自体を不要と指定。nativeホスト直接接続は602fcbdで完了し、旧config/approval/raw_jsonは未使用fileとなった。旧拡張oracleを読む試験と生成toolも残る。charterなし、親native-sodashitsu T2の継続。

## 目的 / ゴール
本体の未使用旧実装と拡張専用比較データを物理削除し、通常機能だけをnative試験で検証する。旧版との同時運用や変換は提供しない。

## ユーザーストーリー
- US1: 新規利用者として不要な互換部品を本体からなくしたい。旧仕様を保守する負担を減らしたいから。（AC1, AC2）

## 対象範囲
旧host src/config4file・src/approval.rs・protocol/src/raw_json.rs、fixtures/extensions6file、generate-launch-oracle、flow_rate/flow_outbox/launch_environmentの旧oracle受入を削除し、必要な流量・環境検査は手製native試験へ。旧contracts smoke入口を解除し、current文書/親進捗を同期。

端末のxterm互換profile/quirkとtools/compat本体/旧contracts台帳は親T3で整理する。旧toolsの参照はcurrent acceptanceではなく、削除予定の未使用artifactとして区別する。git/aidev過去記録は履歴のまま。converterは作らない。現行登録/承認/保存/起動/Node/Python/Vueの通常機能は変えない。

## 機能 / 非機能要件
- F1: 未使用旧module/専用fixture/生成toolを削除しalias/代替readerを追加しない。
- F2: 流量のburst/refill/debt/refund/rollback、Outboxの有界FIFO/coalesce/drop、環境cap除去/明示ctx/PATH/OS値はnormal native試験で検証する。
- F3: full/autonomous aidev、root実装、重要点検/cross/fresh final/committed外部13smoke、task別local commit、途中pushなし、稼働環境と実state不変更。

## 完了条件
- [x] AC1: 対象旧file/fixture/generatorが存在せず、製品sourceと現在の受入が参照しない。残るT3範囲を明記。
- [x] AC2: native流量/環境/host試験と全consumer静的検査、外部13smoke、独立review/local着地が成功し、親T2を完了して端末整理へ継続する。

## 調査事項
rootが全source/consumer/fixture/toolを照合し、現行権限/OS/path/queue通常機能を削除しない境界を確定する。
