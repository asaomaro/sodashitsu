# テスト結果: native拡張stream

## 実行したもの
- `cargo test -p sodashitsu-extension-host --test lines --test logs`: native line5＋logs6、11 passed / 0 failed / 0 skipped。
- `cargo test -p sodashitsu-extension-host --features test-support --lib process::io::`: 9 passed / 0 failed / 0 skipped、非対象6 filtered。新規の長行通知がbyte permitへ収まり次行へ復帰する試験を含む。
- `cargo test -p sodashitsu-extension-host --features test-support --test process`: 隔離したRust/Node子の入出力・逆圧・停止・受理済queue/packet所有・回収13 passed / 0 failed / 0 skipped。
- `cargo test -p sodashitsu-extension-host --features controller --lib retained_log_tests`: 2 passed / 0 failed / 0 skipped、非対象28 filtered。8MiB/32件/LRU/evicted件数をUTF8 capacityで検証。
- 合計35試験。IO/process/retentionのraw出力はt1-*-tests.txtに保持。
- extension-host clippy all-features/all-targets -D warningsと新stream exampleのclippy: 成功。
- `cargo check --workspace --all-features --all-targets --locked` / `cargo fmt -- --check`: 成功。
- `./scripts/smoke --streams`: production default featureだけのmemory line/log境界に成功。
- `./scripts/smoke --lines`: 本番CLIでfile/hexのnative7 invocations成功。
- root旧decoder/UTF16/専用oracle参照不在audit: 成功、native-audit.jsonにcommand/exit/output保持。JSON/config等の後続scopeを不在と偽っていない。

## 受け入れ基準ごとの判定
- AC1: pass — 全split/各chunk size/1byte入力、CRLF/BOM/invalid/partial/exact/over/一回通知/復帰/constructorを検証。
- AC2: pass — 標準lossy結果とchunk不変、Unicode文字境界、byte capacity/ring/tail/EOF/finish/拒否/Debug非漏洩を検証。
- AC3: pass — String型の全consumer、retention byte/LRUと実process IO/逆圧/停止を検証。全consumer compiler check成功。
- AC4: pending — cross指摘0、committed外部5入口smokeとfresh finalをT3で実施。

## 失敗の証跡
このラウンドで試験失敗や不具合指摘は発生していない。T1/cross独立点検の指摘0。通常仕様変更のnative試験へ置換し、旧oracle一致を受入として走らせていない。

## 起動確認（smoke）
committed外部worktreeで実施予定。

## 未検証の穴
JSON raw UTF16/ECMA・request/reply/config/approval/state/launch登録adapterは親T2の次leaf。共通旧fixture資料/terminalは親T3。実server/Vue/拡張serviceと正式性能は親T4以降で結線・検証する。このstream部品の合格を全製品の完成と扱わない。稼働環境/実state不変更。
