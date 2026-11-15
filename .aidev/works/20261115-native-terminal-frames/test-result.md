# テスト結果: native端末フレーム

## 実行したもの
- `cargo test -p sodashitsu-protocol --no-default-features --test frames`: 5 passed / 0 failed / 0 skipped。
- `cargo test -p sodactl --tests`: frame診断4＋line診断3、計7 passed / 0 failed / 0 skipped。旧oracleを参照せずnative入力だけを使用。
- `cargo clippy -p sodashitsu-protocol -p sodactl --no-default-features --all-targets -- -D warnings`: 成功。
- `cargo check --workspace --all-features --all-targets --locked` / `cargo fmt -- --check`: 成功。API変更後の全consumerコンパイル整合を検証し、旧JSON/line比較を実行しない。
- `./scripts/smoke --frames`: production release CLIのfile/hexを15回実行、UUID/raw bytes/Unicode/BOM/不正frame/invalid hexを検証。
- docs/terminal-frames.mdのhex例をrelease CLIで実行し、UUIDとraw Hi bytesが一致。
- root不在auditはnative-audit.json。lossy UTF8の一致はCLIテストのassertion表示2箇所だけで、runtimeのframe復号はstrict。現行test/smokeに旧binary fixture・TextDecoder再現・RangeError参照なし。

## 受け入れ基準ごとの判定
- AC1: pass — UUID16bytes/全byte値/BOM/Unicode/寸法とborrow pointerを検証。
- AC2: pass — 全header切詰めとmagic/version/type/nil/UTF8/zero寸法、input/output/snapshotのexact4MiB/overを正負試験。
- AC3: pass — native CLI file/hexとerror区分、IO/usage/16MiB共有境界、debug lineの通常診断、旧compat別名の拒否を検証。
- AC4: pass — cross/fresh final指摘0、committed4377534の外部auth/domain/frame release smoke成功、local task commit済み。親T2は部分完了として次cleanupへ継続。

## 失敗の証跡
このラウンドで試験失敗や不具合指摘は発生していない。T1独立taskcheck指摘0。

## 起動確認（smoke）
```text
smoke: 20261115-native-terminal-frames
$ cd /tmp/soda-native-frames-external-hw6_lnvg/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-frames-external-hw6_lnvg/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-frames-external-hw6_lnvg/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
smoke: pass (exit 0, 3 本)
```

HEAD/worktree/config exact bytes復旧hashはexternal-smoke-env.json。

## 未検証の穴
JSON/UTF16/ECMA/extension/host lineの旧処理は次leaf、共通旧fixture/索引とterminal/xterm処理は親T3で削除する。現在の受入はnative auth/domain/frameのみ。WebSocket/Vue/実PTY/完全なCLIと正式性能は未完了で親が担当。稼働環境/実state不変更。
