# 調査 · 受け取った会話のエンジン履歴への登録

## 調査の問い

1. 受領済みのアーカイブを、現在の作業先のエンジンが読める形にどう登録するか。
2. 既存名前の保護と探索の打切りを区別し、既存のRustの検査から何を共有できるか。
3. 公開受付、実ファイルの配置、再開の操作をどこで分け、それぞれ何を観測できるか。

## 固定TypeScript版の実装と試験入力

固定版 `176b20258b2082fa92b70abebc07e08e3023caef`。 `packages/server/src/work/SessionTransfer.ts:148–203` は先に確定したアーカイブと履歴登録を分け、登録できなければアーカイブと警告を返す。

- Claudeの履歴は `CLAUDE_CONFIG_DIR || ~/.claude` の `projects`。設定済みルートと既定ルートの両方で重複を拒否。PJのディレクトリー名は環境指定またはASCII英数以外を `-` にしたPJパス。各行の文字列cwdを書き換えて、`<session-id>.jsonl` を作る。 override は既存のliteral basename規則で検査する必要がある。
- Codexは `CODEX_HOME || ~/.codex` の `sessions/YYYY/MM/DD`。 `archived_sessions` も含めて重複を拒否。 `rollout-YYYY-MM-DDTHH-MM-SS-<session-id>.jsonl` を作り、 `session_meta` と `turn_context` の `payload.cwd` を現在PJに変更する。現在UTC時刻を使う。履歴の他の内容は保持する。
- 固定版の `assertAbsent`（同 `:230–245`）は候補名の大小文字を折り、深さはClaude 1/Codex 3、最大10万エントリー・5秒。リンク、読取りエラー、上限に達した場合は登録しない。ルートのENOENTは不在。名前一致だけでも既存履歴として保護する。
- 固定版の `:150–152` は `["claude","--resume",<id>,<案内の指示>]` または `["codex","resume",<id>,"-C",<現在のPJ>,<案内の指示>]`。下流の起動は文字列をshell実行せずargvを渡す。 `SessionTransfer.test.ts:33–52,90–94,117–122` は記録とcwd、同時登録、過去日付とarchived_codex、設定差し替えを確認する。

## Rustの共有候補

- `crates/agent-usage/src/source.rs::Sources` が既に既定と設定済みのClaudeルート、Codexの日付ルートの選択を持つ。 `source/history.rs` は表示の時間・件数の打切りをpartialで表す。履歴が一覧に出ないことを「ID不在の証明」に使わない。既存のread-only探索のFD保護と日付・名前のパーサーは再利用できる。
- `source/export.rs::scan` と `verify_transfer` は書き出しと受取りで完結JSONLと会話ID、SHA-256を共有した。登録はアーカイブ内 `transcript.jsonl` の実FDで行い、全文のASTを保持せずに一行ずつ検証・cwdを書き換える。出力長が伸び続ける入力に上限が要る。固定版のrename・linkの前確認と公開後の効果は、現行の `persist::atomic::PreparedWrite` の作成専用の仕組みが出発点になる。
- `runtime/work_transfer/archive.rs` と `runtime/work_binding/transaction.rs::Project` は、受領IDと元ペインIDから相対公開先を決める。現在の設定値と作業先の物理同一性を持ち、公開前に `Owner` と設定版を再確認できる。元のアーカイブは履歴を書いた後にもそのまま保持する。
- `persist::file::ParentDir::names` はFD下の上限・soft/hard期限を区別する。上限に達した不在、リンクを含む不在、親が変更した不在を、登録可能な探索結果に混ぜない。新規作成専用renameは最終名の衝突を防ぐ。異なる日付やルートへ同時に新しい同一IDを登録する処理は、調査と公開を共通の登録排他でつなぐ。外部の同UIDエンジンが仕組み外で書き込める限界を仕様に記録する。
- `runtime/panes/tests/agent_resume_ws.rs` と `scripts/smoke_agent_history.py` にパスに空白を含めた実PTY起動、A/Bの別作業先、受付前の実OpenSSH切断を観測できるfixtureがある。現行APIの履歴検索 `agent_sessions` と再開 `agent_resume` を使い、インストールした履歴を起動側まで確認できる。

## 設計への申し送り

- 受領要求の `Manifest` と生成済み受領相対パスを再利用する。登録時は保存済みの `transcript.jsonl` を実ファイルで開く。生の記録のSHA-256を確認し、メモ内容は既存アーカイブで参照する。
- 標準履歴はエンジン自身も書けるため、Rust側で直列化できる登録要求間と、同じOSユーザーの外部処理との競合を分ける。検索中に見るディレクトリーはFDで保持し、その名前と変更の有無を照合する。無関係な多くのディレクトリーのFDを完了まで保持する設計にはしない。完成名のCreateOnlyと既存の保存効果の扱いを優先する。
- `Cargo.lock` に jiff 0.2.45 が既にあり、ローカルの同版ソースに `Timestamp::now`、`to_zoned` と `strftime` がある。UTCの日時階層を作る選択肢として、外部コマンド追加や自前の日付演算を避けられる。
