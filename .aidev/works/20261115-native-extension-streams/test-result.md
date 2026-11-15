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
- AC4: pass — cross/fresh final指摘0、committed6f9f68bの外部native5入口smoke成功、task別local commit済み。次JSON/configへ継続。

## 失敗の証跡
このラウンドで試験失敗や不具合指摘は発生していない。T1/cross独立点検の指摘0。通常仕様変更のnative試験へ置換し、旧oracle一致を受入として走らせていない。

## 起動確認（smoke）
```text
smoke: 20261115-native-extension-streams
$ cd /tmp/soda-native-streams-external-a8yholnu/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-streams-external-a8yholnu/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-streams-external-a8yholnu/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-streams-external-a8yholnu/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-streams-external-a8yholnu/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
smoke: pass (exit 0, 5 本)
```

HEAD/worktree/config exact bytes復旧hashはexternal-smoke-env.json。

## 未検証の穴
JSON raw UTF16/ECMA・request/reply/config/approval/state/launch登録adapterは親T2の次leaf。共通旧fixture資料/terminalは親T3。実server/Vue/拡張serviceと正式性能は親T4以降で結線・検証する。このstream部品の合格を全製品の完成と扱わない。稼働環境/実state不変更。
