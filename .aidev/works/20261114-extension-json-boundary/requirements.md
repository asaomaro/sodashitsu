# 要件: 拡張のJSON値と応答境界

## 背景 / 課題
request decoderはheaderとraw paramsを検証するが、paramsは元lexemeを借用するだけ（crates/extension-host/src/request.rs module契約）。原典はparseExtRequestによるJSON.parse後の値をhandlerへ渡し、ExtensionProcess.send（原典:380–418）がJSON.stringifyして送信する。重複key/数値丸め/非有限数/UTF16/key順をrawなJSON転送と混同すると、Rust hostが処理・応答する値が移行前と変わる。

## 目的 / ゴール
拡張との要求・応答で、宣言した有限予算内のJSON値が原典と同じ意味/送信表現になり、処理上限や内部エラーでも未完成の行を送らず、応答idや不正行counterを取り違えない状態。

## ユーザーストーリー
- US1: 拡張作者として、Node拡張とRust拡張のJSON値/応答の扱いを一致させたい。なぜならbackend移行で要求の意味や応答idが変わると既存拡張が壊れるため。（AC1, AC2, AC4）
- US2: 実行基盤の利用者として、大きい/深いJSONや遅い拡張が無制限のメモリ/処理を生まないようにしたい。なぜなら軽量な基盤と継続運用を保つため。（AC3, AC4）

## スコープ
protocolのJSON値正規化とextension-hostのext.result/ext.error応答境界、有限予算、原典oracle、既存outbox/transportへ渡すrelease fixture/smokeを対象にする。未実装host/controllerが安全に値を渡せる共通境界を先行して閉じる。
実service methodのrouting/権限/scope/spawn controller/再起動/package導入/server/UIは別workに残す。Node拡張のランタイムは据置き、backendへJavaScript engineやNode常駐を追加しない。完全なJavaScriptオブジェクト機能（getter/proxy/toJSON/循環参照等）の実行基盤は作らず、JSONから得られる値と明示した結果欠落を扱う。

## 機能要件 / 制約
- 同じJSON入力に対する原典JSON.parse→JSON.stringifyの文字列/数値/array/object/key順/duplicate last-wins/negative zero/非有限/UTF16の出力を、原典実行の固定fixtureと比較する。出所とruntime/hashを記録する。
- valid RequestIdからext.resultを構成し、成功/失敗とresultの明示欠落・nullを区別する。idなし要求に紐づく応答は生成しない。ext.errorは既存RequestErrorの固定code/messageを維持する。本文を診断に入れず、NDJSON改行を注入できない。
- 入力/出力と処理用領域/作業量を有限にし、深い/重い入力もstack overflow/panicにしない。上限はresearch/designで旧4MiB入力/8MiB outbox等の実契約と対応付けて固定し、追加拒否差が必要なら記録する。
- 予算超過では未完成のJSON/応答を返さず、呼出側が停止/拒否を判断できる固定errorを返す。既存Outboxへは完成行だけ渡し、借用input/permitの寿命を破らない。business errorと不正行counterを勝手に混同しない。
- JSON構文の妥当性は既存の実績あるparserに委ね、無検証raw文字列を応答へ埋め込むAPIにしない。defaultのstd-only部分を重くせず、追加依存/featureとlicenseを明示する。
- 一次照合はroot、元source/live/stateは不変更。fixture/実processは独立temp内。検証と独立点検後taskごとlocal commit、途中pushせず履歴を保持し、deliver後も親の残taskへ進む。

## 完了条件
- [x] AC1: 原典oracleで数値（丸め/閾値/境界/-0/overflow）、文字列（制御/escape/BOM/孤立surrogate）、object順/重複/array/未知deep等を比較し、宣言した予算内のJSON正規化を検証する。
- [x] AC2: ext.result成功/失敗、有限数とUTF16のid、idなし/欠落result/nullの区別、ext.error固定message、escaping/行の形と旧出力を比較する。
- [x] AC3: 全予算境界/深さ/作業量/破棄で部分出力・無限保持・stack overflowがないことを試験し、default依存と採用依存を確認する。追加の拒否差を完全互換と表示しない。
- [x] AC4: 既存request decoder→JSON値境界→response→Outbox/実Node・native fixtureのrelease往復、workspace checks/default/release/外部worktree全smoke、taskcheck/cross/final reviewを通し、残る上位host責務を記録する。

## 未確定事項
数値のECMAScript表現を実績あるRust実装で満たせるか、逐次/構造化処理のCPU/メモリ上限、出力枠とLFの責任、deep入力の原典挙動、予算超過時のhost接続契約をresearchで確認する。
