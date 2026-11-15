# テスト結果: native認証状態

## 実行したもの
- `cargo test -p sodashitsu-server --all-features`: 24 passed / 0 failed / 0 skipped（worker 1、lifecycle 17、values 6）。
- auth feature単独のvalues試験、server no-default-features試験: 成功。後者は認証を無効にする構成で実行対象0件。
- `cargo check --workspace --all-features --all-targets --locked`: 成功。他crateの旧oracleを実行する受入試験ではなく、API削除後のコンパイル整合を確認。
- `cargo clippy -p sodashitsu-server --all-features --all-targets --locked -- -D warnings` / `cargo fmt -- --check`: 成功。
- `./scripts/smoke --auth`: production featureだけのrelease成果物が新規生成・login・Cookie・保存・native再初期化・reset・logoutを通過。
- root不在audit: auth旧symbol/旧oracle参照なし。scrypt/chronoと不要な依存を削除。native-audit.jsonにcommand/exit/出力を保持。UUIDのwasm向け依存はlockに含むがnative実行依存には含まない。

## 受け入れ基準ごとの判定
- AC1: pass — 旧reader/crypto/日時/Cookie/専用oracle/traceを削除。必須項目・型・未知項目・version・重複・不正secretの拒否を検証。
- AC2: pass — 256bit生成／verifierのみ保存／UUID世代／login／TTL境界／touch／後退時計／native再初期化／Cookieを検証。
- AC3: pass — queued/active reset/Logout・store失敗・runtime終了・未poll・accepted intent取消・queue境界・snapshot順の試験とT1独立点検R2を通過。
- AC4: pass — committed 33b7480の別worktreeでproduction auth入口成功、config exact bytes復旧。cross/fresh final指摘0、local task commit済み。

## 失敗の証跡
通常試験では失敗なし。T1独立点検でnullable record受理を修正し、修正部分だけ戻した再buildで新規回帰試験が失敗することを確認した。生出力は[negative-null-record.txt](negative-null-record.txt)。正対照は[positive-null-record.txt](positive-null-record.txt)、完全復旧のhashは[null-record-proof.json](null-record-proof.json)。

## 起動確認（smoke）
```text
smoke: 20261115-native-state-auth
$ cd /tmp/soda-native-auth-external-qz448ljq/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
smoke: pass (exit 0)
```

外部worktreeとHEAD/config復旧hashはexternal-smoke-env.jsonに記録。

## 未検証の穴
HTTP/WS、実ファイル保存、プロセス再起動をまたぐ失敗reset、実stateの耐久性はこのleafの対象外。memory storeからのnative再読み込みだけを検証。製品全体、domain/protocol/extension/terminalの旧処理除去と正式性能は未完了で、親workが引き続き担当する。
