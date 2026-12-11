# 要件定義: 残る追加形式・画面間の質問操作の正式受入（T13.02.extended-questions）

## 目的
`docs/migration/progress.json` の `T13.02` 最後の未受入段階 `T13.02.extended-questions`（残る追加形式・画面間の質問操作を使う）について、既に受入済みの TUI 6 形式・2 TUI 競合（`20261129-native-tui-question-forms`）および SSH 遠隔質問（`T8.20`・`20261120-native-remote-pane-questions`）に加え、採用済み Vue における追加質問形式（条件分岐 `show_if`・複数選択 `multi`・テキスト編集 `edit`・取消）および **複数ブラウザー画面間（2 つの実 Chromium コンテキスト）での同時配信・回答同期・取消同期・フォーカス復帰**を、既存の `sodashitsu-server` `pane_questions` 単体試験群と固定 release バイナリー＋実 Chromium 2 画面 E2E スモーク `scripts/smoke_web_extended_questions.mjs` で検証し正式受入する（本段階受入により `T13.02` は 7/7 完全受入となる）。

## スコープ
- 対象:
  1. `sodashitsu-server` の `pane_questions` 単体試験群（ローカル・遠隔ブリッジ・ソケット失効・同時画面枠の検証）の再確認。
  2. 隔離環境（`0700`・`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）の固定 release `target/release/soda`・`target/release/sodactl` と **2 つの実 Chromium ブラウザーコンテキスト（画面 A・画面 B）**による E2E スモーク `scripts/smoke_web_extended_questions.mjs` の作成と `.aidev/config.yml` `smokeCommands` 登録:
     - **追加形式（`multi` + `show_if` 条件分岐 + `edit` 初期値編集）＋ 2 画面間の回答同期**:
       - 同一 `soda` サーバーへ接続した画面 A・画面 B の両方が開いている状態で、実 PTY ペイン内から `sodactl ask` で `single`（条件トリガー）・`show_if` 付き条件設問・`multi`・`edit`（初期テキスト付き）を含む質問を発行する。
       - 画面 A・画面 B の両方で質問ダイアログが可視 DOM に表示されることを条件待機で確認する（`waitForTimeout` のみに依存しない）。
       - 画面 A で条件トリガーを選択すると `show_if` 条件設問が可視化されること、`multi` 選択と `edit` 編集を行って送信すると `sodactl ask` が終了コード `0` で正確な回答 JSON を標準出力へ返すこと、画面 A・画面 B の**双方**から質問ダイアログが閉鎖されること、画面 A のフォーカスが `.xterm` へ復帰しブラウザー側で観測する実 PTY エコー（WebSocket `framereceived`＋実行証拠）が通ること。
     - **2 画面間の明示取消同期**:
       - 2 問目の `sodactl ask` を発行し画面 A・画面 B の両方で可視表示を確認したうえで、画面 A から明示取消（`Escape` またはキャンセルボタン）すると、`sodactl ask` が `status == "cancelled"` で終了し、画面 A・画面 B の双方から質問ダイアログが閉鎖され、フォーカス復帰・実 PTY エコーが継続すること。
     - **健全性・境界**: 未認証 HTTP `401` 拒否、`pageErrors == 0`、レガシー経路リクエスト `0` 件。
  3. `docs/migration/progress.json`（`T13.02.extended-questions` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`（`T13.02` 完全受入 7/7、完全受入行数 46→47/67）・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - 他行の未受入段階（`T13.03.*`・`T13.04.windows`/`macos` 等）は変更しない。
  - 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
  - Node 初回移行・旧互換コードは持ち込まない。

## 受け入れ基準
- [x] AC1: `sodashitsu-server` の `pane_questions` 単体試験群が全通過している。
- [x] AC2: 隔離 release `soda`/`sodactl`＋2 実 Chromium 画面（`scripts/smoke_web_extended_questions.mjs`）で、`single`→`show_if` 条件出現・`multi`・`edit` を含む `sodactl ask` が画面 A・画面 B 双方の可視 DOM に配信され、画面 A の回答送信で `sodactl ask` が終了コード 0・正確な回答 JSON を返し、画面 A・画面 B 双方のダイアログが閉鎖し、画面 A の `document.activeElement` フォーカス復帰とブラウザー観測の実 PTY エコーを確認できる。
- [x] AC3: `scripts/smoke_web_extended_questions.mjs` で、未認証 HTTP `401` 拒否、2 問目の `sodactl ask` に対する画面 A からの明示取消で `status == "cancelled"` 返却および画面 A・画面 B 双方のダイアログ閉鎖・フォーカス復帰・実 PTY エコー（`pageErrors == 0`・レガシー経路 `0` 件、条件待機のみ）を確認できる。
- [x] AC4: `scripts/smoke_web_extended_questions.mjs` を `.aidev/config.yml` `smokeCommands` に登録し、`./scripts/aidev smoke`（14/14 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T13.02.extended-questions` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
