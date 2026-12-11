# 仕様設計: 残る追加形式・画面間の質問操作の正式受入（T13.02.extended-questions）

## 方針
`T13.02.extended-questions` のうち Linux TUI 6 形式・2 TUI 競合（`20261129-native-tui-question-forms`）および SSH 遠隔質問（`T8.20`・`20261120-native-remote-pane-questions`）は受入済みであり、採用済み Vue（`AskDialog.vue` + Shadow DOM `<ask-form>`）と `sodashitsu-server` の質問配信／競合解決も実装済みである。本 work では原則として製品コードを追加せず（実ブラウザー試験で欠損が見つかった場合のみ最小修正と負対照を記録）、既存の `sodashitsu-server` `pane_questions` 単体試験群と固定 release `soda`/`sodactl`＋2 実 Chromium 画面 E2E スモーク `scripts/smoke_web_extended_questions.mjs` で AC1〜AC5 を検証し、進捗台帳を同期して `T13.02` を 7/7 完全受入とする。

## 非対象・境界
- 他行の未受入段階（`T13.03.*`・`T13.04.windows`/`macos` 等）は `docs/migration/progress.json` 上で変更しない。
- 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
- Node 初回移行・旧保存／旧認証フォールバック・レガシー互換コードは持ち込まない。

## AC ごとの検証設計

### AC1: `sodashitsu-server` `pane_questions` 単体試験群
- 既存の release ビルド済み `sodashitsu-server` lib テストバイナリー（`cargo test --release --locked -p sodashitsu-server --lib pane_questions`）でローカル・遠隔ブリッジ・ソケット失効・同時画面枠の全 `pane_questions` 試験が PASS（0 failed）することを確認する。

### AC2: 追加形式（`single`→`show_if`・`multi`・`edit`）＋ 2 実 Chromium 画面間の回答同期
- 隔離 `0700` 一時ディレクトリ（`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）で固定 release `target/release/soda` を `127.0.0.1:0` 起動し、Playwright 実 Chromium で 2 つの独立コンテキスト（画面 A・画面 B）を起動して同一 `soda` サーバーへログインする。
- 画面 A でワークスペースを作成し、画面 A・画面 B 双方に当該ペインが表示されブラウザー受信 WebSocket フレームで PTY 準備完了を確認する（`waitForTimeout` のみに依存せず条件待機する）。
- 画面 A の実 PTY 内から `target/release/sodactl ask --timeout 20000` へ以下を含む JSON を stdin で渡す:
  - `single` 設問（`mode`: `detail` / `simple`）
  - `show_if` 条件付き設問（`mode == "detail"` のとき出現する必須 `text` 設問）
  - `multi` 設問（複数チェックボックス）
  - `edit` 設問（初期値 `initial` 付きテキスト編集）
- 画面 A・画面 B **双方**の可視 DOM に質問ダイアログ（`dialog[open]`）が現れることを条件待機で確認する。
- 画面 A で `mode = "detail"` を選択すると `show_if` 設問が可視化されることを確認し、条件設問・`multi` 2 項目・`edit` 編集後テキストを入力して送信ボタン（`決定` / `回答を送る`）を押下する。
- `sodactl ask` が終了コード `0` で終了し、標準出力 JSON に `status == "answered"` および全 4 設問の正確な回答値が含まれること、画面 A・画面 B **双方**から質問ダイアログが閉鎖されること、画面 A の `document.activeElement` が `.xterm` へ復帰しブラウザー側 WS フレーム（`framereceived`）＋実行証拠ファイルで実 PTY エコーが通ることを確認する。

### AC3: 未認証拒否・2 画面間の明示取消同期・健全性
- 未認証 HTTP リクエスト（`POST /api/v1/workspaces`）が HTTP `401` で拒否されることを確認する。
- 2 問目の `sodactl ask --timeout 20000` を発行し、画面 A・画面 B **双方**の可視 DOM に質問ダイアログが表示されることを確認したうえで、画面 A から明示取消（`Escape` またはキャンセルボタン）を実行する。
- `sodactl ask` の出力 JSON が `status == "cancelled"` であること、画面 A・画面 B **双方**の質問ダイアログが閉鎖されること、画面 A のフォーカスが `.xterm` へ復帰しブラウザー観測の実 PTY エコーが通ること、および両画面で `pageErrors == 0`・レガシー経路リクエスト `0` 件であることを確認する。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `node scripts/smoke_web_extended_questions.mjs` を追加し、`./scripts/aidev smoke`（14/14 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T13.02.extended-questions` のみを `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` および他段階は不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成（`T13.02` 7/7 完全受入、完全受入行数 46→47/67）、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T13.02` 行を `受入済` へ更新し、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過を確認する。

## 受け入れ基準との対応
- AC1: `sodashitsu-server` `pane_questions` 単体試験群全通過。
- AC2: `scripts/smoke_web_extended_questions.mjs` による `single`→`show_if`・`multi`・`edit` と 2 画面同時配信／回答同期／フォーカス復帰／ブラウザー観測 PTY エコー確認。
- AC3: `scripts/smoke_web_extended_questions.mjs` による未認証 HTTP `401`、2 画面明示取消同期（`status == "cancelled"`）・フォーカス復帰・PTY エコー、`pageErrors == 0`・レガシー 0 件確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（14/14 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
