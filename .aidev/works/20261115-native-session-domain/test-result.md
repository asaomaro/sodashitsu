# テスト結果: native session domain

## 実行したもの
- `cargo test -p sodashitsu-domain --all-targets`: 10 passed / 0 failed / 0 skipped。nativeモデル、全scope参照、欠落null、unknown、duplicate、比率、depth、entity/text/serialized byte境界を検証。
- `cargo clippy -p sodashitsu-domain --all-targets -- -D warnings`: 成功。
- `cargo check --workspace --all-features --all-targets --locked` / `cargo fmt -- --check`: 成功。旧oracleを受入として再実行せず、全consumerのcompiler整合を確認。
- `./scripts/smoke --session`: production releaseでfresh UUID/workspace/panes/split/group/focus/roundtrip/不正参照拒否に成功。
- root旧symbol/consumer/比較tools不在audit成功、native-audit.jsonにcommand/exit/output保持。getrandom/serde/uuidは既存registry依存を再利用、追加packageなし。

## 受け入れ基準ごとの判定
- AC1: pass — native新規/empty/UUID/Unicode/分割/複数workspace/tab/group/focus/zoomとf64/u64 roundtripを検証。
- AC2: pass — JSON/typed入力の正負・参照・上限を検証。検証済みdocumentを不変公開し、I/Oを持たない。
- AC3: pass — 旧reader/scalars/schema/normalizer/oracle/captureを削除。API consumerと旧fixture引数を同時更新。
- AC4: pass — cross/fresh final指摘0、committed 87dec57の外部auth+domain release smoke成功。local task commit済み、親T1を完了してprotocol/extensionへ継続。

## 失敗の証跡
このラウンドでは通常試験の失敗と実装の不具合指摘は発生していない。tasks doccheckで旧example更新を後タスクへ置く計画不整合1件を修正しR2指摘0。T1 taskcheck指摘0。

## 起動確認（smoke）
```text
smoke: 20261115-native-session-domain
$ cd /tmp/soda-native-domain-external-shijvvep/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-domain-external-shijvvep/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
smoke: pass (exit 0, 2 本)
```

HEAD/worktree/config exact bytes復旧hashはexternal-smoke-env.json。

## 未検証の穴
このleafはcoreモデルだけ。実ファイル保存・PTY起動/復元・HTTP/WS/画面とサービス固有のview/assistant/履歴/sidebar状態は親T4以降で結線・追加する。全製品の機能や正式性能が完成したとは扱わない。稼働環境/実state不変更。
