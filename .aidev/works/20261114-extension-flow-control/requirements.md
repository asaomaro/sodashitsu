# 要件: 拡張の流量制御と送信待ち

## 背景 / 課題
Rustの行codec/process/起動準備は実装済みだが、hostに必要な要求数/byte流量と通知集約が未実装。全体W2aの次の独立検証可能な部分として実装する。
利用者の最新指示: 全タスクをaidevで進め、検証・点検したタスクごとにlocal commit。途中push禁止。全タスク完了時に履歴を書換えずまとめてpush。方針確認以外はworkの区切りでも停止しない。

## 目的 / ゴール
拡張hostが資源量を制限しつつ、通知を集約・破棄でき、非破棄応答を黙って失わない状態。

## スコープ
stdのみのTokenBucket/DebtBucket、既存のrate定数、bounded送信queue（droppable/coalesce/ext.dropped）、過剰サイズ/満杯の明示結果。呼出側の時刻で再現可能にする。
対象外: spawn連結pump/JSON routing、登録/承認/scope、stderrログ整形/restart、他OS backend、live切替、性能達成判定。host全体は未完成と明示する。

## 制約
既存rateとqueue上限を維持。時刻逆行でrefillしない。借入bucketの待機を切り捨てない。
Coalesce置換で上限を超える旧経路があっても、Rustでは8MiBを超えず明示的に落とす。非破棄行が入らなければstop要求を返す。承認やsandboxの代用ではない。

## ユーザーストーリー
- 拡張利用者として、大量の通知が応答を押し出さず、サーバを際限なく占有しない状態を求める（AC1–AC3）。
- 保守担当者として、旧規則との比較と差分を追える状態を求める（AC4）。

## 完了条件 (受け入れ基準)
- [ ] AC1: 旧Token/Debtを原本から実行した出所/hash付きfixtureと比較し、burst/refill/refund/時刻逆行/借入・待機切上げを確認する。
- [ ] AC2: 512行/8MiB（LF込み）を常時守り、古いdroppableから除去、ext.panes置換、破棄数の引継ぎを検証する。
- [ ] AC3: 非破棄応答が入らない場合は明示StopRequired、droppableはDropped。popで受信した行はqueue所有を離れ、transport予算と二重の無制限queueにならないAPI/責任を文書化する。
- [ ] AC4: 既存機能の回帰、fmt/clippy/tests/buildと外部smoke、独立taskcheck/cross/final reviewを通す。タスクごとのlocal commitと継続方針を記録し、途中pushしない。

## 未確定 / 調査
旧send/flushの順序とcount付通知の再破棄、clockの扱いをresearchで固定する。GUIなし。
