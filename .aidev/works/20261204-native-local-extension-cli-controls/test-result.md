# 検証記録: 通常CLIの拡張管理

## 実行したもの
- root実行・隔離HOME/一時state/network/PID namespace。T1初回 `cargo test --release --locked -p sodactl --test ext_cli --test cli`: 新規3+既存4=7件PASS、29.326秒。[結果](evidence/ext-cli-tests-v1.json) [生ログ](evidence/ext-cli-tests-v1.log)。
- 独立T1 R1の受理範囲修正後、影響する `--test ext_cli` 3件だけ再PASS、19.974秒。[結果](evidence/ext-cli-tests-v2.json) [生ログ](evidence/ext-cli-tests-v2.log)。unique Rustは7件（再実行を重複加算しない）。通常CLIはintegration testのCARGO_BIN_EXEを構築するため、別の全体ビルドは不要。
- rootがfixtureを事前読解し、listener待機を有限化し、想定要求終了後の追加接続を検出するよう補強。duplicate JSONは妥当な一覧のreadyだけ重複させ、他の欠落で落ちる形を避けた。
- T1独立点検R2指摘0。共有client/Server/サーバー/TUI/保存は不変更。既存の無関係なRust・実TTY・ブラウザ回帰は実行しない。

## 受け入れ基準ごとの判定
AC1–AC4のCLI引数/対象解決/応答と異常の境界は実CLI試験でPASS。私有の実拡張と通常サーバーでの結合はT2の正式smoke一回へまとめる。AC5のAGENTS方針は編集中、AC6の正式smoke/独立最終/strict/統合は未完了。

## 失敗の証跡
このラウンドの試験実行では失敗していない。独立点検で見つけた新規実装の修正を含む。既存不具合の回帰修正ではないため、新機能のguardを外す変異試験は追加しない。

## 未検証の穴
正式実サーバー結合は次工程。新しいTUI管理・遠隔・他OS・資源比較は範囲外で、進捗には加算しない。

T1後の `cargo fmt -- --check` はexit0。`--help` のext両行とexit0も確認済み。正式結合の配布3本は[一度だけ記録した識別](evidence/candidate.json)を参照。T2新fixtureはroot全文読解とPython AST確認、shellはsyntax確認で、実サーバー結合は未実行。
