# 別エージェントへの引き継ぎ（2026-12-10）

## 再開場所と最初の操作

- 作業フォルダは `/workspaces/sodashitsu-rust`。`/workspaces/sodashitsu` はTypeScript版であり編集しない。
- ブランチは `feature/native-workspace-organization`。同じフォルダで再開する。新規cloneだけでは未コミットの既存作業・`.git` 内の私有提案や検証成果物は引き継がれない。
- `AGENTS.md`、この文書、`.aidev/current`、current workの `state.yml`・`tasks.md`・`decisions.md`・`review.md`・`test-result.md` を読む。
- aidevスキルが使えるエージェントでは `aidev-00-start` から再開。スキルが未登録なら `/home/asaomaro/.agents/skills/aidev-00-start/SKILL.md` と共通 `protocol.md` を読み、リポジトリの `./scripts/aidev` を使う。状態・metricsを手で編集しない。
- workは `20261205-native-web-design-parity`、full/autonomous、人間ゲートなし。state.current は最後に承認された `tasks`、coding/startはD123の着手として記録済み。coding完了承認やT4のチェックはまだ行わない。

## 完了した最後の製品変更

`7c2ce82aa202cd5f3fb462a0082fdec4db9988b4`（D122、GitHub作業ブランチへpush済み）。Grokの現在台帳利用量・Cursor親afterフックの数値/モデル/effortを既存Vueへ接続。Cursorの新規hooks設定に必要なversion1を出す修正も含む。

通常releaseのsoda/sodactlと既存Vueで、両providerのペイン情報・ダッシュボード、同pane別会話への切替時に古い値が消えること、Cursor新規設定の実生成物を検証した。domain/protocol、CLI11、Web17とVue型/Vite、対象server14件が成功。実vendorの自然発火/実モデル生成の証拠にはしない。

検証証跡は current workのtest-result/reviewと私有 `.git/aidev-notification-fixtures/next-t4-grok-cursor-usage/`、実行receipt/logは `.git/aidev-notification-fixtures/local-work-inspection-primary/`。通常binary、server libtest、候補assetsは保存済み。変更していないD122を再ビルド・再試験する必要はない。

受入重み82.7%、完全受入67.2%（45/67、部分20、未受入2）。D122の限定checkpointを正式T4全体受入には数えていない。T4の残差、T6/T7、cross/fresh final、コミット済み別worktreeの正式smoke、配布Vue切替とmain統合は未了。

## 今回の再開対象 D123

Grokの現在子一覧→子自身のsubtree台帳→正式終了履歴から公開本文・子自身利用量を開く操作。D123の方針・対象・ACはdecisions/tasksに追記済み。**D123の製品コードはまだ一切採用していない。** 私有提案を完成・点検してから採用する。

私有資料の基点は `.git/aidev-notification-fixtures/next-t4-grok-children/`。

1. `design-v2.md` と `design-review-v1.md` / `design-review-v2.md`：root読解済み、独立Solの4Must/4Shouldは設計上解消。v1は経緯として保存する。
2. `impl-domain-v1/api-v1.md`：domain/server間の案。前半に旧 `birth_witness() -> String` 記述が残るが、最新追記の `ProviderChildRef::birth_witness(&self) -> Option<String>` が正しい。GrokだけSome、64桁小文字hex。Agentのoptional fieldはNoneならwireから省略。他providerのwireは維持する。
3. `impl-domain-v1/tree/`、`proposal-v1.patch`、`target-files.txt`：domain/Source/protocol/Web strict codec/Clientの**作成途中・未検証**。作者は完了報告前に利用制限で停止した。patchが存在しても完成とは扱わない。既存Source/DTOとの整合、テスト、patchとtreeの一致を確認し、必要なら完成させる。`edit-fold.py` 等の編集スクリプトは点検せずに実行しない。
4. `impl-server-v1/proposal.patch`、`manifest.md`、`tests.md`：server/既存Vueの私有完成案。rootはパッチ前半まで読解。**独立実装点検は利用制限で未実施、コンパイル/実行も未実施**。domain案とのAPI整合を確認して点検する。最終成果物として信頼しない。
5. `gui-v1/check-grok-children.mjs` / `README.md`：既存GUI原型の限定試験草案。未構文確認・未実行。root側で全文読解・実際のselector/field確認を行い、通常候補と同じバイナリで実行する。

原典は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`（read-only）。`../next-t4-residual-audit/audit-v1.md` と `grok-primary-v1.md` の末尾訂正も読む。rootはGrokSubagentRecords/Reader/GrokChildObservations、usage/SubagentUsageResolver/Service、正式history統合テストを直接読解済み。

重要な訂正：旧live grantからのGrok履歴usage fallbackは拒否されるが、正式な `agent.subagent_history_usage` は別のopaque terminal entryで子台帳を読める。正式履歴usageを「原典でも非対応」として削除しない。現子本文・fork・子送信は今回の対応から許可しない。現在子の初回usage openは表示したbirth witnessへ固定し、同UUIDの新attemptへ黙って付け替えない。

担当ファイルを重ねない：domain側はagent-usage/protocolとweb/srcのcodec/Client。server/Vue側はcrates/server、native-composition/native-child-usage/native-projection、adoptedのSubagentInfo・既存Panelへの最小witness伝播。モデル/effortの出所とGrok報告USD/費用partialを既存欄へ渡し、新画面を作らない。

## 保全する既存の未コミット作業

以下11pathはD122着手前から存在し、今回の変更と混ぜずに保全してある。reset/cleanや一括stageをしない。D123のownedファイルだけを正確なmanifestでstageする。

- crates/sodactl/src/workspace.rs
- crates/sodactl/src/workspace/organize.rs（untracked）
- crates/tui/src/connection.rs
- crates/tui/src/connection/workspace_organization.rs（untracked）
- crates/tui/src/input.rs
- crates/tui/src/interactive.rs
- crates/tui/src/view/tab.rs
- crates/tui/src/view/tab/workspace_management.rs
- crates/tui/src/view/tab/workspace_organization.rs（untracked）
- web/src/components/WorkspaceOrganization.vue（untracked）
- web/src/components/WorkspaceSession.vue

## 継続時の約束と検証

- 既存Vueの画面/制御とTSロジックを読んで再用。旧設定/保存/初回引継ぎの互換コードは本体へ追加しない。
- 上流はSol medium、実装・試験準備・独立点検はTerra medium。ただし利用制限で中断したレビューは未完了と明記し、新しい実行環境で独立contextを確保する。
- Rustは既存release target、`--release --locked`、`CARGO_BUILD_JOBS=2`。対象sourceはcompiler終了まで固定。先に短いdomain/protocol/Web/型検査と独立点検をまとめ、重いserver/通常binaryの再コンパイルを繰り返さない。
- `cargo fmt --all`は禁止。owned Rustだけ `rustfmt --edition 2024 --config skip_children=true`。実行コマンド/exit/対象binary識別とlog参照を残し、未実行を成功扱いしない。
- 私有HOME/state/port/fixtureで実行し、元TS稼働環境・実資格情報を変更しない。runnerは `.git/aidev-notification-fixtures/workspace-organization-primary/run-owned.py`（umask077で起動）。実行receipt用の既存 `local-work-inspection-primary/run-command.py` を再用する。
- Vue型検査は `pnpm --dir web exec vue-tsc --noEmit -p tsconfig.candidate.json`。候補テストは `vite.candidate.config.ts --root .` を指定する。通常configで対象0件を成功と数えない。
- 各完了単位をlocal commitし作業ブランチへpush。PR不要、履歴を保持する。mainへは全体の正式検証・独立最終review後にmergeする。

引き継ぎ時点でcompiler/GUI/試験/サブエージェントの実行はない。利用者は別エージェントへの引き継ぎを依頼しており、ここから元セッションは製品実装を進めない。

## 作業フォルダ名の訂正（2026-12-10）

実フォルダを `/workspaces/sodashitsu-rust` へ変更した。Gitのworktree接続を修復し、現在の引継ぎ資料・D123草案のパスと私有実行helperを更新した。過去の実行receipt/logにある旧パスは当時の実行場所なので書き換えていない。古い私有recipeを再実行するときは、main作業フォルダの絶対パスとcwdを現在の名前に直して使う。既存のsmoke用worktreeのフォルダ名は変更していない。バイナリ・検証結果は再作成していない。


## 不要な検証フォルダの整理（2026-12-10）

利用者の指示により、稼働プロセスのcwdと未保存変更を確認し、Rustの旧検証worktree27個と、TypeScriptのmainへ統合済みworktree4個を `git worktree remove` で削除した。Git履歴・既存ブランチは削除していない。`/workspaces`直下の関連フォルダは40個から9個になった。

開発本体 `sodashitsu` / `sodashitsu-rust`、参照元 `sodashitsu-main-live-assistant-agents` と、TS側の未統合6worktree（final-unit-fixtures、native-prepare-null、signin-cleanup、signin-policy-fix、transport-final-timers、transport-zero-custom）は保全した。Rust本体の既存11path WIP、D123草案、保存済みbinary/receiptと共有web依存は保持している。

旧kitty-cli-smokeの未保存metrics.yml 1件は `.git/verification-folder-cleanup-backup/` に元ファイルとpatchを退避。削除計画・HEAD・依存symlink・実行結果は `.git/verification-folder-cleanup-{inventory,ts-audit,plan,results}.json` に保存した。残った未統合worktreeの整理はこの削除に含めない。従来の `sodashitsu-local-work-smoke-dec04` も削除済みのため、正式smoke時は現在のコミットから新しい隔離worktreeを作成する。
