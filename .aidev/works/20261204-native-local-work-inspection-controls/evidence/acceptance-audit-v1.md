# T9.04.workspace の受入範囲の文書照合

## 判定

現時点は `remaining`。前監査で残った利用操作は今回の通常CLI・両通常TUIと固定配布の試験記録に対応する。照合した文書に、この利用操作のほかにT9.04.workspaceを残す具体的な一般操作は記されていない。現workがAC6、正式な外部worktreeのsmoke、cross、独立fresh final、必要な修正再点検、strictを通過し、記録と履歴を保持してmainへの統合・pushを完了した時点で、この行全体を `accepted` にできる。T3のチェックは実装・登録済みsmokeの初回結合確認を記録する。正式受入の証拠は後続工程で確定する。［現work requirements.md:42–57、tasks.md:16–23,44–51、test-result.md:55–62、decisions.md D7］

## 台帳の文言と前後の証拠

- 固定行の表題とnoteは「残る作業先・ファイル管理をCLI・TUIで行う」「設定・固定、ファイル、Gitの残る一般操作と必要な入口を確認」。前監査は親T8.02の「現行の作業先調査と候補選択、作業先の固定・解除」とその上位の通常CLI/TUIを完成するT9を対応付けた。T8.02の既存受入のうち通常HTTP/Vueの参照が根拠となり、T9.04.workspaceで残った面が通常CLI/TUIの参照と確定している。前監査中の会話固定workの完了待ちは、現台帳の progressNote が会話固定・メモの通常API/CLI・Linux両TUI、正式smoke、cross・独立最終の受入を記録しているため解消済み。［docs/migration/progress.json の T9.04.workspace、前work acceptance-scope.md:7–18］
- ワークスペースの作成・改名・終了・移動、明示PJの照会・設定・変更・解除、ファイル一覧・名前／本文検索・閲覧・既存UTF-8編集と保存結果の再照会、Git状態・履歴・コミット差分・未コミット差分は前監査が通常CLI/TUIの受入証拠と対応付けている。会話固定・変更・解除、メモの一覧・読取り・作成・版付き更新等は現台帳の受入記録が補う。［前work acceptance-scope.md:11–18、docs/migration/progress.json の T9.04.workspace progressNote］
- 前監査が指定した最後の操作は、明示設定したローカルPJとClaude Code/Codexを選び、出所・部分結果付きの規約とスキル候補の一覧から、規約またはスキルの版付き本文・指定した相対付属資料を読み、古い結果を明示更新で取り直し、通常端末へ戻ること。今回の通常CLIは `workspace reference list/read` と既存 `workspace project get` を用い、両通常TUIは引数なし／明示state-dirで `Ctrl+B i` を用いる。通常認証と既存参照契約、原文SHA・安全な表示・現在性、取消と描画/ACK後の復帰はいずれも設計・ACに対応する。［前work acceptance-scope.md:20–24、現work requirements.md:20–38,42–57、design.md:28–76,103–114,137–149］
- test-resultは、通常CLIの独立コマンドと実HTTP/PJ、通常TUIを同一固定pairで16実TTYシナリオ、相関と前後の管理接続情報の判定を個別に外した負対照および同一保存positiveの復元、PJ/files/Git、会話固定/メモ、質問・通常入力の関連回帰を記録している。16件はT3の全通過を引用し、内包したT2の13件と重ねて数えない。既存HTTP基線の通過と既存Vueの契約再利用は文書で確認できる。専用Vueテストを今回実行したという記載はなく、今回の証拠を専用Vue実行へ拡張しない。［現work design.md:7–11,124–135、test-result.md:35–62］

## 受入後の更新案

- `status` を `accepted` にし、既存 `evidence` を維持した上で現workの `test-result.md` と正式な最終レビュー文書の確定したパスを追加する。正式smoke、fresh final、strict、統合の成立は確定記録に従う。`id`、`title`、`note`、`weight` は固定。
- `progressNote` は既受入のPJ・ファイル・Git・会話固定/メモを踏まえ、通常CLIとLinux両通常TUIの規約/スキル候補・本文・相対付属資料、出所・部分結果、旧結果の退役と明示更新、ACK後の同run入力復帰を追記する。固定pairの16実TTY、関連回帰、負対照・同一positive、および実際に確定した正式gateの証拠を短く添える。
- 追加の対象行はT9.04.workspaceだけ。T8.02は既受入。T9.04.git-localを含む他のT9.04行、他OS、SSH/別machine、remote、デスクトップへ受入の加算は生じない。

## 境界

一般ファイルの新規作成・削除・改名、Git書込みは前監査でも対象外。明示した設定PJを使うファイル・Gitと、会話に固定されたPJの担当ペイン用操作や会話転送は文書上の別契約。今回の操作は候補の参照であり、規約やスキルの実行・導入・編集、プラグイン有効化、外部URLや任意ルートの探索、会話起動や実アカウント、非Linux、固定pane/tab・グラフ内窓、SSH/別machine、Web/desktop専用画面、旧Node互換や初回移行は対象外。［前work acceptance-scope.md:16–24、現work requirements.md:18–26,34–40、decisions.md D1/D3］

この判定は指定文書だけの内部照合。源泉コード・依存・外部資料の一次照合、実行、進捗計算、台帳やGitの変更はrootの担当。
