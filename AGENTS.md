# Sodashitsu Rust版

作業フォルダは`/workspaces/sodashitsu-rust`。製品名Sodashitsu、server/端末版は`soda`、外部CLIは`sodactl`。

## 最優先方針（2026-11-15）
完全に新規利用を始めるユーザー向け。Node版の初回引継ぎ/旧保存・認証形式/後方互換/JSやxtermのquirk再現は本体から削除し、今後実装しない。設定変換が必要になった場合だけ独立コンバーターとし、本体へ組み込まない。旧workの互換受入やgolden完全一致指示は失効した。最新は`docs/migration/policy.md`と`.aidev/works/20261115-native-sodashitsu/`。

Nodeは通常のJS拡張実行、Pythonは音声合成に使う。VueはRust版のcurrent APIへ直接接続する。native portrait/chat/notice/settingsと必要時WebViewを実装する。Rust版自身の通常保存/復元/更新は製品機能。

## 操舵室プラットフォーム UI 刷新方針（2027-01-02 利用者指示・最優先）
- 既存 TypeScript 版 Vue のデザイン・画面構成（herdr 模倣のサイドバー等）への完全一致フェーズは完了し、**統合エージェント開発プラットフォームとしてのネイティブ操舵室 UI 刷新**へ移行する（以前の 2026-12-05「既存 TS 版 Vue の画面構成へ完全一致」指示より優先する）。
- **レイアウト骨格**: パターン B（VSCode 型左端アクティビティレール＋モード別サブナビ＋全幅メインステージ）。`ScreenSwitcher.vue` を廃止し、左レールへ統合する。`🧭 船長`・`🔔 要対応` は端末監視と両立する右ドロワー併用を許容する。D11（PTY 0×0 防止の `BaseScreen` 常駐）とモバイル導線は維持する。
- **PJ モデル**: 「ワークスペース」を「プロジェクト（PJ）」へ改称し、PJ フォルダは推奨・任意（フォルダ選択で PJ 名自動補完）。`builtin:workspace`（「端末アプリ」）およびワークスペース間のパネル移動は廃止し、ファイルブラウザ・Git 表示は PJ 直下の標準機能として刷新する。
- **段階移行**: Phase 1A（アクティビティレール骨格＋画面再編）→ Phase 1B（要対応インボックス＋PJ 展開帯［端末・ファイル・Git・PJアプリ］＋`builtin:workspace` 廃止）→ Phase 2（チャンネル型連絡板）→ Phase 3（タスクボード `work_items` ＋ 船長［デスクトップアシスタント統合］）→ Phase 4（Outlook/Teams 外部インボックスコネクタ）→ Phase 5（TUI 反映）。

## Vueの採否と外観（2026-12-05 利用者指示・旧基準）
- ブラウザ画面は既存TypeScript版Vueのデザイン・画面構成・操作導線へ完全一致させる。再構成したnative-webを維持すること自体を目的にしない。
- 変更前に既存Vueと依存するstore/action/client-core/protocol/入力・接続制御および試験を解析する。再構成版の試験成功だけで既存との同等性を保証したと判断しない。
- 既存版が品質・機能で優れている領域は既存実装を採用し、同じ責務の再構成側を廃止する。既存機能を独自の管理画面として再設計しない。
- 既存Vueにない有用画面は候補と理由を整理して利用者へ提示する。候補は自動で本採用しない。既存画面の再利用は、旧保存形式・初回移行コードを本体へ持ち込む許可ではない。
- 外観は同じ条件のブラウザ画像で比較する。未接続の機能を、外観だけ用意して受入済みとしない。

## 進め方
- full/autonomous aidev。各taskを検証/必要な独立点検後local commitし、その都度GitHubの作業ブランチへpushする。Rust移行はPR不要。workの結合検証・独立最終review・strict検査を通した後、作業ブランチをmainへ自律的にmergeし、mainもpushする。コミット履歴を保持し、squash/rebase/force pushはしない。mainの更新を取り込んで競合を解消した場合は、影響する検証と独立点検を通してから統合する。利用者判断が必要な場合以外、leaf deliverでも止まらず次へ進む。（2026-11-29の利用者指示。以前の途中push禁止・PR作成を前提とする指示より優先する。）
- 進捗は `docs/migration/progress.json` の固定重みによる利用経路別受入率を主指標とし、完全受入率も併記する。受入時に台帳・`docs/migration/progress.md`・親台帳を同期し、`python3 scripts/migration-progress.py --check` と前回JSON比較を行う。基準変更による再算定を実績増分とせず、工数や納期の比率には使わない。
- `./scripts/aidev`がstate/metricsの唯一の更新経路。旧互換移行workはabandoned履歴であり、全機能Rust化はnative親workへ継承した。
- 上流はSol medium、実装・試験準備・独立点検はTerra mediumを基本とする。rootが一次source/依存照合・実行・工程記録・Gitを担当し、独立contextはdoccheck/taskcheck/cross/fresh final。重要な状態/保存/権限/所有taskにtaskcheck、doc/見た目/testのみはcrossへ。最後の独立reviewと修正再reviewは省かない。
- **aidevのworkは、利用者が一連の操作を完了できる機能単位でまとめる。** 同じ機能のサーバー・Vue・CLI・端末版は同じworkに置き、実装と検証はwork内のtaskに分けてローカルコミットする。別workに分ける目安は、それぞれに独立した受け入れ条件があり、単独で検証して完了できること。
- 結合検証と独立最終レビューはwork単位で行う。全体テストの重複実行を避け、変更に応じた範囲の検証と、コミット済みの差分を別worktreeで起動するスモークテストを使う。
- 大規模互換基盤の追加を優先せず、cleanup後は起動して使えるnative server/CLI→PTY/Vueを先に結線する。

## 検証と記録を変更規模に合わせる（2026-12-04 利用者指示）

- tasksで変更箇所・壊れ得る利用操作・それを確認する既存試験を対応させる。通常は変更したcrate/機能の試験を一度実行する。変更しないサーバー・TUI・保存・他OSの全面再試験を固定セットにしない。共有経路の変更、競合解消、実際の退行の疑いがある場合に、その影響範囲を追加する。
- 大きなreleaseターゲットのコンパイル前に、静的点検と短時間で終わるdomain/protocol等の対象試験を先行し、見つかった修正をまとめる。数分掛かるserver/TUI全体のコンパイルを、点検指摘のたびに繰り返さない。短時間の型検査・単体は独立点検と並行してよい。コンパイル開始後は対象の製品ソースを終了まで固定する。
- 結合の全ケースは、コミット済み別worktreeでの正式smokeに一本化する。途中は新規・高リスク部分の限定試験だけを行う。同じ候補をtask内・結合・正式で重複実行しない。ヘルプなどの軽微な変更後は、その確認と影響する試験だけにする。
- 負対照は、不具合修正の回帰テストが修正前に失敗することを確認するときに行う。新機能の全ガードを意図的に外す変異試験を一律の完了条件にしない。必要な異常系・権限・取消・結果不明の試験は残す。
- taskcheckは重要な状態・保存・権限・所有の変更に限定する。crossはtask間の契約・入口・手順の不整合だけ、fresh finalは最終差分と全AC・検証証拠を点検する。両者に同じ全体精査やテスト再実行を依頼しない。修正再レビューは修正差分と影響範囲に絞り、nitだけで工程を差し戻さない。独立最終レビューは維持する。
- 証跡は対象HEAD、変更有無、コマンド、exit、必要な配布物・fixtureの識別とログ参照を基本にする。同じbinary/fixtureのSHAは一度記録して参照する。通常runごとの全source・全runtimeファイルmanifestや、成功ログ全文の重複転記は不要。変異試験では対象sourceのbytes/mode復元と同一positiveの識別、狙った失敗の生出力を残す。
- 既存の型・API・試験・fixtureを再利用する。workごとの汎用検証基盤を新設せず、文書は差分固有の判断・AC・対象・検証範囲に絞る。既存機能にない便利操作や、未変更領域の堅牢化を移行の必須範囲へ追加しない。

## 不変条件
- 元repo `/workspaces/sodashitsu`、固定参照 `/workspaces/sodashitsu-main-live-assistant-agents`、稼働server/PTY/実state/実資格情報は不変更。試験は明示的なfixture/隔離state/portだけ。
- 新規workspace/tab/pane/agent等はUUID。native current保存のIDを再採番しない。unknown version/不正shapeは拒否、旧formatを推測して救済しない。
- 現行configのoptional/defaultとmissing state初期化は通常機能。旧版を読むためだけのdefault/fallback/aliasは作らない。
- accepted process/IO/保存/失効intentはcaller取消で失わず、完了/不明/取消を区別する。失効通知はqueued/active/dropまで所有。別process拡張はOS sandboxではない。
- sourceは機能調査/同条件性能比較だけに用い、旧挙動とのbyte一致を合格条件にしない。標準VT/UTF8/JSONと通常機能の対応は検証する。
- PSS/RSS/Private Bytes等は条件・群・単位を併記。正式未測定/未検証を受入済みとしない。
- `cargo fmt -- --check`を使う。`cargo fmt --all`はvendor pathまで再帰するため使わない。owned kernelのmemory patch/unsafeは別途点検する。
- 所有者を検査するテストは、user namespace による UID の変化を避け、私有 HOME・tmp と明示した fixture を使う。
- この移行作業のRust検証は既存のrelease targetを再利用し、`cargo test --release --locked ...`を使う。プロファイル未指定で新しいdebugビルドを始めたり、workごとの全量targetを増やさない。正例と負対照で再buildが必要な場合は、正例のテストbinaryも保存し、同じ修正済みbinaryで関連範囲を検証できるようにする。生成物の削除は今回作成した範囲を確かめずに行わない。

<!-- aidev:conventions -->
- E2E → .aidev/conventions/e2e-observe-browser.md
- 回帰修正 → .aidev/conventions/regression-negative-control.md
<!-- /aidev:conventions -->
