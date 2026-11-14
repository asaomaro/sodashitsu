# 要件: 拡張入力の流量とログ

## 背景 / 課題
W2aの有界transportは実装済みだが、flowの桶が実readへ未結線で、改行しない拡張のCPU負荷と複数拡張の合計流量を制御できない。stderrはraw packetのままで、既存の有限ログ表示へ未対応。

## 目的 / ゴール
承認後に起動される拡張の出力が有界な処理速度と保存量で扱われ、不正な出力中も停止でき、既存ログの文字と件数を維持できる状態。

## ユーザーストーリー
- US1: 実行基盤の利用者として、多量/非改行出力の拡張が他の処理を圧迫せず、診断ログを読める状態にしたい。なぜなら軽量化と異常時の追跡を両立するため。（受入AC1–AC4）

## スコープ
対象は実stdout/stderr readのbyte課金、stdout行の要求枠、協調yield、共有合計枠、取消可能な待機、stderrのUTF8復号/文字sanitize/行上限/リング/途中行/EOF。
対象外は登録/承認/scope、method routing、params正規化、restart、package配布、実server適用、Windows/macOS backend。

## 非機能要件 / 制約
既存の明示program/argv/envとbounded packet所有権を維持する。共有枠は複数拡張で使える。待機で停止/receiver破棄が詰まらない。既定std利用へruntimeを強制しない。ログ/エラーで任意payloadをサーバ診断へ漏らさない。元repo/liveは触らない。

## 完了条件
- [ ] AC1: 原典のrate定数/最小chunk課金/行枠/16行または8msのyieldに沿って、実readとemitを制御する。非改行stdout、stderr、共有合計枠、時計/待機の試験を持つ。
- [ ] AC2: rate待機/queue待機中もstop/receiver破棄に応答し、byte予算の所有と子の回収を維持する。
- [ ] AC3: 原典stderrのStringDecoder/改行/UTF16切り詰め/制御文字sanitize/200行ring/途中行/EOFを出所付きoracleと比較する。上限を超える直接入力は明示拒否し、内部保存を有界に保つ。
- [ ] AC4: Node/native実出力で流量制限とログを確認し、workspace checks/release/隔離smoke/独立taskcheck/cross/final reviewを通してtask別local commitする。host全体の完成とは呼ばない。

## 未確定事項
原典のログ定数とUTF8不正分割、rateのread/emit順、共有時計の設計をresearchで確認する。UI変更なし。
