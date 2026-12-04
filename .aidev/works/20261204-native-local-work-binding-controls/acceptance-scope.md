# T9.04.workspace の受入範囲の照合

2026-12-04、現行Rustリポジトリ内の親要件、固定台帳、作業記録と入口を照合した。

## 判定

現workが正式受入に達したら、通常CLI/TUIの会話固定とメモの証拠を追加し、T9.04.workspace は remaining のまま、固定重み 1/12 の加算を待つ。残る具体的な操作は、**通常CLI/TUIの利用者が設定済みのローカルPJを指定し、Claude Code／Codex向けの規約・スキル候補を出所付きで調べ、候補を選んで本文や付属資料を読む**こと。

固定台帳の「残る作業先・ファイル管理をCLI・TUIで行う」と「設定・固定、ファイル、Gitの残る一般操作と必要な入口を確認」を、親T9「current CLI/TUIを完成する」とその依存T8に照らした。親T8.02の「現行の作業先調査と候補選択、作業先の固定・解除」は、参照用 native-work-inspection と固定用 native-work-binding の両方を証拠としている。固定行に規約・スキルという語はなく、この操作を範囲に含める判断は親T8.02とT9の依存関係に基づく。前work後の「会話の作業先固定・メモ等」を具体化し、既存の67親行・各ID・重み・基準2026-11-29-v2を保つ。この現workの受入だけでは accepted 集合も増やさない。［docs/migration/progress.json:1994–2005］［親 tasks.md:62–66、185–188、213］［親 requirements.md AC4、AC8、AC16、AC17］

## 操作と証拠

- ワークスペースの作成・改名・終了と移動は既存の通常TUI受入と前workの通常CLIで確認済み。PJ照会・設定・変更・解除、一覧・名前／本文検索・閲覧、既存UTF-8編集、一回の保存と同じ文書IDによる結果再照会は、main bb43022a に統合された前workのAC1–5、AC-I1–5。配布の両通常起動・実PTYとCLI、正式別worktree 11シナリオ、Rust 592件・Web 24件、cross／fresh final指摘0を記録している。［.aidev/works/20261129-native-tui-workspace-management/test-result.md「修正後の正式起動確認」］［.aidev/works/20261204-native-local-workspace-tools/test-result.md:6797–6851］
- Git状態・履歴・コミット差分・未コミット差分は既存 T9.04.git-local の通常TUIと前work AC6の通常CLIで揃った。既存実Git/実TTYによる履歴・部分PJ・変更・同run復帰と、前workの通常CLI四読取りが対応する。［docs/migration/progress.json:1915–1922］［.aidev/works/20261128-native-local-workspace-git-review/test-result.md:88–114］［.aidev/works/20261204-native-local-workspace-tools/test-result.md:6828–6841］
- 現workは、通常CLI/TUIで元会話と明示されたローカルPJを確認して固定／変更／解除し、メモの一覧／読取り／作成／版付き更新、結果不明時の観測、再起動後の再読取りを提供する。AC1–6とAC-I1–5はこの範囲。実CLI・実TTY、古い確認IDを保持した会話・PJのABA拒否、前workの回帰、cross R2指摘0を確認した。閲覧時点ではT4チェック・コミット済み外部worktree正式スモーク・fresh finalの最終結果が未記載。［.aidev/works/20261204-native-local-work-binding-controls/{requirements,tasks,test-result,review}.md］
- 規約・スキル参照は現行Rustの通常HTTPとVueで受入済み。通常ログインから /api/v1/work/inspect でエンジン別の規約と候補を取得し、/api/v1/work/read で候補の本文と付属資料を読む。既存受入資料はCLI/TUIを上位に残し、現行CLI/TUIソースには両参照APIを呼ぶ入口が見当たらない。sodactl work skill list/read はT7.11の固定PJ・担当ペイン権限による別経路。通常PJのファイル検索はエンジン別の規約優先やユーザー・エンジン・管理者の候補の出所を扱わない。固定操作で選ぶ候補はPJ設定済みワークスペース。［docs/work-inspection.md:3–26、35–46、末尾］［.aidev/works/20261117-native-work-inspection/requirements.md:17–27、test-result.md末尾］［crates/server/src/runtime/http/work.rs:27–28、web/src/client.ts:2039–2047、crates/sodactl/src/workspace.rs:128–171、485–489、crates/sodactl/src/project_read.rs:32–48、282–300］［親 tasks.md:173、186］

親T8.01〜T8.04とT9.04.workspaceの対応を照合した範囲で、現work正式受入後に残る他の具体的な一般操作は見つからなかった。一般ファイルの新規作成・削除・改名、Gitへの書込みは台帳に要求が見当たらず、先行受入資料も対象外としている。通常のファイルとGitは利用者が指定するPJを使う。現workが会話の固定先へ暗黙に読み替えないことはAC5に明記されている。固定PJの担当操作・会話転送は別契約で受入済み。SSH先、他OS、Vueの専用管理は別項目。［.aidev/works/20261204-native-local-workspace-tools/requirements.md「対象外」］［.aidev/works/20261204-native-local-work-binding-controls/requirements.md「対象外」、AC5］［親 tasks.md:169–174、191］［docs/migration/progress.json:2008–2050］

## 次の利用単位

**作業前に設定済みPJの規約と関連スキルを調べ、必要な本文や付属資料を読んで端末作業へ戻る。** 通常CLIと両通常TUI起動から、設定PJとClaude Code/Codexを明示し、出所と部分結果を確認し、候補を選んで版付き本文・付属資料を読む。PJ変更・期限・切断後は同じ候補の利用を止め、明示更新から選び直す。読み取りのまま安全に表示し、画面を閉じた後は同runの描画・ACKを確認して通常入力に戻る。現行HTTPの境界と上限を保ち、スキルの実行・導入・編集や新しい遠隔入口は含めない。

一つのworkの中で、現行HTTPを使う通常CLIとJSON／終了コード、実管理画面を使う通常TUIとキー隔離・復帰、実CLIと両通常TUI起動による結合検証・手順の3タスク程度にまとめる。隔離環境の実PJ・実TTY/PTYで、出所の異なる同名候補、本文と付属資料の原文、PJ変更時の旧候補退役、同run入力を一連で確認する。既存Vueと担当ペイン専用操作は 関連する回帰を確認する。この経路の正式受入時に固定段階の加算を再判定する。

製品検証の再実行、外部資料／固定TSとの照合、正式受入、台帳・Git更新はこの監査の範囲外。
