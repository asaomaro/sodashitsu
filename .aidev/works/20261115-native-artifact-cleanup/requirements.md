# 要件: 未使用互換artifactの撤去

## 背景 / 課題
利用者は初回引継ぎも互換処理も不要と明示。native親T1/T2と端末のnative切替は完了したが、tools/compat、旧oracle/fixture、古いsource hash/patch台帳が残る。charterなし。親native-sodashitsu T3の最後の整理。

## 目的 / ゴール
新規Rust版のsource・受入・開発手順が旧一致基盤へ依存せず、必要な通常性能比較と安全な出力/第三者ライセンスを保ち、起動可能serverへ進める状態。

## ユーザーストーリー
- US1: 新規利用者/開発者として不要な旧比較処理とfixtureを保持せず、current機能だけ保守したい。不要な分岐と実行入口を減らせるから。（AC1）
- US2: 開発者として同条件性能比較と出所/ライセンスを保ちたい。不要な互換性受入と通常の計測を混同せず性能を確かめられるから。（AC2,AC3）

## 対象
未使用tools/compatとfixtures/contracts、旧binary-frames/extension-lines oracle、xterm parameter用notice（対象code撤去済み）の整理。通常性能toolが使う出力先ガードとfrozen source identityをperformance側の現行責務へ直接分離する。owned forkのライセンス/出所と現在変更範囲を正す。current docs/旧属性参照を整理。Git/.aidevとdocsの歴史的測定rawは改変しない。

## 対象外
converter、旧reader/alias、製品機能の変更、元repo/固定参照/実state/稼働serverの変更。正式性能/他OS/実serverは親後続。通常Node拡張/Python/Vue/UTF8/VTとnative自身の保存は維持。

## 制約 / 分割
full/autonomous/root直列実装、task別local commit、途中pushなし。重要な性能出力先ガード/consumer接続はtaskcheck、文書と旧artifact削除はcross、全体fresh final/外部committed smoke。数十fileを越す旧artifact群は変更機能で分ける: 性能依存解除をT1、純削除/資料をT2。新しい互換橋は作らない。

## 完了条件
- [ ] AC1: current source/tool/scriptにtools/compat/旧fixture/hashpatchへの実行依存がなく、未使用artifactを物理撤去。current acceptanceに旧Node一致なし。履歴の保持と現在の削除を区別。
- [ ] AC2: 性能生成toolの出力先隔離・既存file保護・frozen source検証/通常probeが機能し、参照repoを変更しない。compact Cell/Rowと通常native35試験は変更しない。
- [ ] AC3: scope静的/適切な実起動/外部committed smoke/独立点検・最終review・local着地を完了し、親T3を閉じ起動serverへ継続。正式製品性能は未測定のまま。

## 未確定事項
なし。実consumer探索で通常機能を見つけた場合は直接current moduleへ移し、削除対象へ混ぜない。削除fileと維持fileの根拠をdesignに記す。
