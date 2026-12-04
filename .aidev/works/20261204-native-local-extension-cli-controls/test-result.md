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

## 正式な実サーバー結合

コミット済み f1512178 を既存の別worktreeへ展開し、同じ固定配布3本で隔離した `./scripts/aidev smoke` を**一回**実行した。exit0、17.508秒（外側の隔離と前後確認を含む）。[結果](evidence/formal.json) [生ログ](evidence/formal.log) [簡潔な呼出しと復元](evidence/formal.py)。root/別treeのHEAD一致、製品変更なし、配布SHA一致、root configのbytes/mode復元を確認。既存のweb/node_modules symlinkは保持した。

```text
smoke: 20261204-native-local-extension-cli-controls
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --extension-cli
native extension CLI smoke passed: list, log, restart, reload, auth and session
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

- AC1: PASS — 実CLI/HTTP fixtureのkey優先・一意id・曖昧/欠落・偽の重複key拒否と、実サーバーの現在の一覧・実拡張stderrログを確認。
- AC2: PASS — 実reload/restartのcompletedを確認し、一覧で実拡張のrunが旧runから交代したことも確認。HTTP fixtureは要求回数/本文/追加再試行なしを確認。
- AC3: PASS — 送信前入力拒否、通常Cookie/Origin、認証拒否、503/切断/不正変更応答を結果不明、strictJSON・応答上限・log相関、出力先失敗の有限phase/code・終了を確認。
- AC4: PASS — rootが実helpと利用手順の4操作/出力/終了/結果不明/部分書込を照合。
- AC5: PASS — AGENTSへ影響別テスト、正式結合の一本化、受入済み領域の再利用、回帰修正のみの負対照、簡潔な証跡、点検の役割を反映した。
- AC6: 実行部分PASS — 正式smokeとcross指摘0。fresh final、strictと履歴保持main統合は後続ゲート。

## 現在の未検証の穴

当work内の実行上の穴なし。独立最終と着地は後続。TUI拡張管理・遠隔・他OS・資源比較は本workの対象外。サーバー/TUI/保存を変更していないため全面再試験は省略し、受入済みserverを再利用した。進捗の担当/予約/拡張milestoneはまだ残る機能があるため、全体受入率は据え置く。

## 最終点検と範囲
独立fresh finalは指摘0。7 unique Rustと正式結合1件を確認。担当/予約/拡張のmilestoneには他の残作業があるため状態はremainingを維持し、進捗note/evidenceだけを同期する。基準・重み・受入率は変更しない。

`./scripts/aidev verify --strict` はdeliver承認後exit0/OK。進捗checkと前回JSON比較も同じ固定定義でPASS、受入重み511279/9240と82.58690314660464%を維持。
