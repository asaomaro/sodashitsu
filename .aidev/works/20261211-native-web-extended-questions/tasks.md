# タスク分解: 残る追加形式・画面間の質問操作の正式受入（T13.02.extended-questions）

## タスク
- [x] T1: `sodashitsu-server` `pane_questions` 単体試験群の再確認
      AC: AC1
      検証: release ビルド済み `sodashitsu-server` lib テストバイナリー（`cargo test --release --locked -p sodashitsu-server --lib pane_questions`）を実行し、全試験 PASS（0 failed）を `test-result.md` へ記録する。
- [x] T2: 2 実 Chromium 画面 E2E スモーク `scripts/smoke_web_extended_questions.mjs` 作成・単独実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: `node scripts/smoke_web_extended_questions.mjs` を単独実行し、隔離 `0700` 環境の固定 release `soda`/`sodactl`＋2 実 Chromium コンテキスト（画面 A・画面 B）で (1) 未認証 HTTP `401` 拒否、(2) `single`→`show_if` 条件出現・`multi`・`edit` を含む `sodactl ask` の 2 画面同時可視配信・画面 A 回答送信・CLI 終了コード 0＆正確な回答 JSON・両画面ダイアログ閉鎖・画面 A の `.xterm` フォーカス復帰＆ブラウザー観測 PTY エコー、(3) 2 問目の 2 画面同時配信→画面 A 明示取消による `status == "cancelled"` 返却・両画面ダイアログ閉鎖・フォーカス復帰＆PTY エコー・両画面 `pageErrors == 0`・レガシー経路 `0` 件を確認したうえで `.aidev/config.yml` へ登録する（全体の `./scripts/aidev smoke` 14/14 本は T3 の台帳同期後の `test` 工程で 1 回のみ正式実行する）。
- [x] T3: 進捗台帳・親台帳の同期と独立 `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T13.02.extended-questions` のみ `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および他段階不変）・`docs/migration/progress.md`（`T13.02` 7/7 完全受入、完全受入行数 46→47/67）・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md`（`T13.02` を `受入済` へ更新）を同期し、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過と独立 `cross` 点検を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_web_extended_questions.mjs`・`.aidev/config.yml` | 追加質問形式・2 画面間回答／取消同期・フォーカス復帰・全スモーク | `node scripts/smoke_web_extended_questions.mjs`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・`T13.02` 完全受入・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` |
