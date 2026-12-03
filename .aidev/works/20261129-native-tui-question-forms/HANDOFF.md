# 再開位置

2026-12-03、利用者の「作業を再開してください」により停止指定を解除。以後はAGENTS.mdのfull/autonomous方針で継続する。

- 実装先は `/workspaces/sodashiitsu-rust`。ブランチは `feature/rust-migration-implementation`。元TypeScriptリポジトリと固定参照は読み取り専用。
- `.aidev/current` は `20261129-native-tui-question-forms`。要件・調査・設計・構造設計・タスク承認済み、coding進行中。
- T1は `b1657be7`、T2は `b21697cd` でcommit/push済み。共有契約43件、Vue関連unit194件と実ブラウザー18件が成功。実行根拠は `evidence/t1-validation.json`・`evidence/t2-validation.json` と `test-result.md`。
- T3の通常ローカルTUIは `b95600b6` でcommit/push済み。関連unit279件成功、独立taskcheck R2指摘0件。再描画中の編集保持と長文カーソル追従の負対照をrootが実行し、検証記録を確定してからT3をcommit/pushする。
- T4の実装とコミット前の結合検証は完了。正式test・review・deliverは未完了。実CLI・PTY・ブラウザーの結合検証、文書、固定バイナリの正式スモーク入口を整備する。全タスクのcross、別worktreeの正式スモーク、fresh final review、strict後に履歴を保ちmainへmerge/pushする。PR不要。leaf完了で停止しない。

## 再開時に読むもの

AGENTS.mdとこのworkの `requirements.md`・`research.md`・`design.md`・`architecture.md`・`tasks.md`・`decisions.md`・`review.md`・`test-result.md`。状態とmetricsは `./scripts/aidev` でのみ更新する。実際のGit状態とtasksのチェックを現在地とする。

ローカル詳細は `.git/aidev-notification-fixtures/question-forms-primary/CURRENT.md` の末尾。途中の停止・実行中記録は履歴であり、末尾の再開記録を優先する。同ディレクトリーのrawログ、source SHA/mode一覧、保存済み正例と負対照、固定バイナリはGitHubには含まれない。別環境では公開evidenceとソースから再検証する。

上流はSol medium、実装・内部点検はTerra medium。一次TypeScript照合、実行、aidev記録、Gitはrootが所有。Rust編集を止めてから既存release targetで `--release --locked` を使う。`cargo fmt --all` 禁止。全量検証の重複を避ける。負対照は元bytes/modeと全入力SHAを復元し、同じ保存済み正例で再確認する。

移行全体の受入率は `docs/migration/progress.json` の固定重みを使う。現在workの正式受入前に加算しない。Node版の初回移行・互換コードは本体へ追加しない。
