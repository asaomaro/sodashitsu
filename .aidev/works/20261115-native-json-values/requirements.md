# 要件: native JSON値の有界処理

## 背景 / 課題
利用者はNode互換処理を不要と指定した。親T2のJSON/拡張を整理するため、JS値正規化の代わりに使う標準JSON値境界を先に確定する。現RawJson/UTF16/ECMA処理のconsumerは多く、同時変更では数十fileへ広がるため、core→request/reply/controller→config/approval/state→旧module削除の順で進める。charterなし。

## 目的 / ゴール
native利用者の通常JSONを、文字列・整数・浮動小数点を勝手に別の値へ変えず、有界なメモリと入出力サイズで読み書きできる状態。

## ユーザーストーリー
- US1: 開発者としてRustの標準JSON値を処理したい。UTF16/ECMAScript固有の表現・正規化を使わずに済むから。（AC1, AC2）
- US2: 利用者として過大な拡張データを早期に拒否したい。小さいwireから巨大な値ツリーが作られるのを抑えられるから。（AC2, AC3）

## スコープ
### 対象
protocolの独立したnative JSON parser/encoder、標準serde_json::Value、UTF8/数値の保持、入力・出力・深さ・node数の上限、native正負試験/release smoke/資料。
### 対象外
旧RawJson/json_values/UTF16 moduleと拡張consumerの撤去は続く独立leafで実施する。現leafは旧moduleへ委譲・変換するadapterを作らない。JSONメソッド別schema/認可/サービスとserver/Vue結線、共通旧fixture撤去/正式性能は親の後続。

## 機能要件
- F1: 標準UTF8とserde_json::Valueを使う。i64/u64は整数として保持し、f64を正確に保存再読込する。孤立surrogate/非有限数/不正UTF8/重複object key/不正JSONを拒否する。BOM除去やJSの数値丸め・キー順・Unicode補正を行わない。
- F2: 入力量・ツリー深さ・node数を、解析中に制限する。全ツリーを無制限に生成してから上限判定しない。既存Valueの出力にも深さ/node数と出力byte上限を適用する。
- F3: JSON出力は標準serializer、有界writerで部分出力を公開しない。失敗を固定的な分類で返し、入力・key・値をerrorへ含めない。
- F4: libraryは純粋処理で、ファイル/ネットワーク/プロセス/認可操作を持たない。独立native production例を提供し、旧source oracleを受入基準にしない。

## 非機能要件 / 制約
root実装/一次確認、full/autonomous aidev、重要taskcheck/cross/fresh final、task別local commit、pushは最後。小規模な独立coreで検証し、直後のconsumer切替へ進む。稼働環境/元repo/実state不変更。旧moduleの除去がまだであることを明記し、親T2完了とは扱わない。

## 完了条件 (受け入れ基準)
- [x] AC1: 通常UTF8/Unicode/BOM文字/escape/整数境界/f64のparse/encode/roundtripでValueが保持される。
- [x] AC2: 不正UTF8/JSON/surrogate/非有限/重複keyとinput/output/depth/node/limits境界の正負が通り、解析中に値の生成を止める。
- [x] AC3: 既存Valueの出力も同じ深さ/node/byte上限を満たし、部分出力・入力内容を失敗時に公開しない。
- [x] AC4: scoped/static/production release、committed外部native smoke/cross/fresh final/local着地を通し、request/reply/controllerのnative切替へ続ける。

## 未確定事項 / 調査
既存serde feature/allocator・streaming deserialize seed、上限定義・数え方・fixed error、既存Valueの検証とwriter、後続consumerの境界を調査で確定する。
