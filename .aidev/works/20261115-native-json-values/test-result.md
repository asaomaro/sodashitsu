# テスト結果: native有界JSON

## 実行したもの
- `cargo test -p sodashitsu-protocol --features json --test native_json`: 8 passed / 0 failed / 0 skipped。標準Value/Unicode/整数/f64/negative-zero/重複/不正入力とlimitsのexact/overを検証。
- native JSON lib/testとproduction exampleのclippy -D warnings: 成功。
- `cargo check --workspace --all-features --all-targets --locked` / `cargo fmt -- --check`: 成功。旧JSON consumerのコンパイルも維持するが、旧oracle一致を受入として実行していない。
- `./scripts/smoke --json`: production json feature例で標準Value/UTF8/整数/f64/roundtrip/duplicate/node/output limitを確認。
- root不在audit: 新core/test/exampleに旧RawJson/UTF16/json_values/ryu-js依存なし。manifestにarbitrary_precision/preserve_orderの有効化なし。native-audit.jsonにcommand/exit/output保持。

## 受け入れ基準ごとの判定
- AC1: pass — 標準key/escape/Unicode/BOM文字、i64/u64境界とf64 bit/negative zeroがroundtripで保持される。
- AC2: pass — syntax/UTF8/surrogate/非有限/重複とlimitsの正負。NodeLimit超過後に不正tailを置いた入力で、全tree生成前の拒否を確認。
- AC3: pass — typed Valueのdepth/node/output上限、有界writerのexact/over、固定errorの内容非漏洩と成功時だけStringを返すAPIを点検。
- AC4: pending — cross指摘0、committed外部6入口smokeとfresh finalをT3で実施。

## 失敗の証跡
このラウンドで試験失敗や不具合指摘は発生していない。T1/cross独立点検の指摘0。

## 起動確認（smoke）
committed外部worktreeで実施予定。

## 未検証の穴
新coreの受入だけであり、旧raw_json/json_values/UTF16/ryu-jsはまだ後続consumerが使用している。次request/reply/controller、続いてconfig/approval/state/launchを直接切替えてから旧moduleを除去する。旧moduleの不在や親T2完了を主張しない。実server/Vue/service/正式性能は親の未完了作業。
