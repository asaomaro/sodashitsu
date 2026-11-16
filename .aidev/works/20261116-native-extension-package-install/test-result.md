# 統合テスト結果: 現在パッケージの導入・管理・実起動

## 実行したもの
- `python3 /tmp/soda-package-parent-integration.py` — 実配布物を使うserver結合2 passed / 0 failed / 0 skipped。全command/outputは`parent-integration.txt`。Rust SDK release observer/完全Node SDK一式と実CLIを使い、private state/root/HOME/port・実WS connection grantで検証した。
- 子01 producerは175 unique、子02 consumerは114 unique。重複suiteを家族合計へ加算しない。各子test-resultのscoped証拠を参照する。
- committed外部worktreeで全21smoke GO。実served Vue58 passed / 0 failed / 0 skippedを含む。親の直接結合2件＋Vue58件を60 uniqueとして記録し、smoke中の既存unit/CLI/SDK suitesは別の起動確認証拠とし重複加算しない。

## 受け入れ基準ごとの判定
- AC1: pass — Rust/Node実配布物を両scopeへCLIで導入しdisabled/無実行、配置bit/hash/target/登録対応を子IO/CLI/独立Pythonと親実serverで確認。
- AC2: pass — 子のheader-only listは空/missing/invalid/unverified・無副作用。payloadを検証済みと偽らない。
- AC3: pass — 子の実管理CLI/IOと親のupdate→disabled→enable→pending→実画面再承認、revokeによる実PID回収を確認。code/data保持は子が実fileで確認。
- AC4: pass — 子のstableFD/競合/CAS/manual binding/期限/取消/commit/cleanup/配置monitorと登録effectを参照。親の受理済IDは既知journalで終端を観測し、結果不明を再送しない。
- AC5: pass — userの通常開始/再起動/サーバー再起動、改変Nodeのside effect未実行、projectの実rootによるpane範囲と偽connection拒否/実画面承認/古いdigest拒否/更新再承認/失効で実Rust/Nodeプロセスを確認。欠落/対象/別state/root/inventoryは子の実検証coreと単独resolver契約で確認。
- AC6: pass — current通常登録/SDKとserver再起動の結合2件、実served Vue全58、既存server/SDK結合を含む全21smokeを確認。旧reader/互換adapter/本体コンバーターは追加していない。
- AC7: pass — 両子の重要taskcheck/cross/fresh final/負対照/scoped static、親全21smokeとfresh final R1指摘0件を確認。
- AC8: pass — 導入/一覧/有効化/停止/削除/更新/不明時の手順と保持の制限をdocsへ反映。家族受入/台帳へ証拠を反映し、local deliver後もT7のservice routingへ継続する。

## 失敗の証跡
親統合testのこのラウンドでは失敗が発生していない。子の開発/正式レビュー修正と負対照の生出力は子test-result/raw txtに保存し、親の失敗件数へ重複加算しない。

## 起動確認（smoke）
外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree` のcommit `69ec893`、独立targetで恒久21項目を完走しGO。raw `parent-external-smoke.txt`、環境証拠は`parent-external-smoke-env.json`。前後clean、main config exact bytes復元済み、前後SHA256は`169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71c`。一時的な外部pathは製品configへ残さない。

```text
  58 passed (4.3m)
native: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
javascript: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
smoke: pass (exit 0, 21 本)
```

## 未検証の穴（skip / 環境不足）
- 子が残した実SDK/CLI/server/current grantとserved Vue/全smokeの結合の穴は上記実行で閉じ、親fresh final R1も指摘なしで完了した。
- 他OS実機・正式PSS/RSS/CPU/latency・配布/通常更新の全体受入はnative親T11。署名/OS sandbox/同一UIDの検査後改変封鎖はこのwork対象外。
- 業務service routingとworkspace/agent/remote、CLI/TUI/desktop/media/残Vueはnative親T7以降に未完了として残す。旧Node初回引継ぎ/互換処理は本体に実装しない。
