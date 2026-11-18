# 調査 — 会話と作業先を固定するための既存の境界

## 調査の問い

- 旧版の固定先は何に結び付き、どんな変更で再指定を求めるか。
- Rustで現在の会話、ペイン、設定済みプロジェクトとその物理実体をどこで確認できるか。
- 保存の確定と、その前に発生した失効・変更を分ける既存部品があるか。

## 判明した事実

- Node版の `packages/protocol/src/work.ts::WorkMethods["work.binding"]` はget/set/clearを持つ。 `packages/server/src/work/WorkContext.ts::binding` がペインの会話を取得し、保存と読取を直列化し、別会話やエンジンとの不一致を拒否する。同ファイルの `scope` はworkspaceのPJ設定、実パス、ディレクトリの識別情報を比べる。旧版の `docs/remote-work.md`「作業先を一度指定する」に、呼出元ペインの束縛と再開時の動作がある。
- Rustの `runtime/panes/hub.rs::Slot::active_run` は、現行run ID、停止要求、所有中のPTYを照合する。 `runtime/panes/owner.rs::Handle::accepts_invocation` は停止のwatch、owner channel、完了を検査する。 `runtime/panes/hub.rs::State::invoke` が同じHub内で `agent_report::Reports` に会話とフックを反映する。 `crates/protocol/src/agent_report.rs::Reports::apply` は終了済み・別エンジン・別会話を区別し、子報告では親会話を変えない。親報告は起動後のランタイムにだけある。
- Rustの `runtime/panes/source.rs::workspace_version` と `runtime/panes/source/workspaces.rs::next` は、PJ設定の変化を示す起動中の世代を持つ。 `runtime/files/inspection.rs::Broker::inspection_binding` と `with_inspection` は通常操作と既存の実資格から対象のPJを照合し、IOを行わない短い採用境界を持つ。 `crates/workspace-files/src/ticket.rs::ProjectSpec` は `sodashitsu_workspace_files::project` が取得した実ディレクトリとdevice/inodeを持つ。UUIDは指定を表し、これらの実資格を生成しない。
- `crates/domain/src/lib.rs::MAX_PANES` は64、 `validate.rs::snapshot` が全ワークスペース合計を検査する。 `runtime/panes/source.rs::Source::current` の情報で、構造から削除されたペインと停止して存在するペインを区別できる。
- `runtime/storage.rs::StateFiles` は状態ディレクトリのプロセスleaseと親FD照合、有界Blocking IOを持つ。 `runtime/machines/catalog.rs::Store::execute` は同じ保管先に対して、既知のディスク内容、recheck、AtomicWriteと実効果を分ける例。 `runtime/files/write.rs::commit_current` と `settle_write` は採用前の有効性と開始済み確定の結果を分ける。 `crates/persist/src/atomic.rs::PreparedWrite::commit_with_check` は確定所有に入った段階で短い最終条件を評価し、同じ親・一時ファイルを確認する。
- 現行HTTPの `runtime/http/work.rs` はPOSTと厳密な上限・エラーの名前空間を持つ。 `runtime/http/agents.rs::preflight` はローカル専用の操作をブリッジのHTTP actorから拒否し、 `runtime/panes/mod.rs::Hub::read_agent_report` は内部呼出でも通常資格を確認する。 `runtime/agents/binding.rs::Target` は実Caller、同一サーバー、source workspace、対象ペインのスナップショットを再確認する。

## 設計への申し送り

- 既存の作業参照・PTY・認証の動作を活かす。同じ会話の再開で保持し、親会話が未報告の起動直後は保存内容が存在しても有効扱いにしない。永続化する会話・PJ情報と、要求を守る起動ごとの世代を分ける。
- 保存の判定に現在runの生存と親会話の世代を加える必要がある。取得した証明が別スレッドのI/O終了後も再検査できる経路が必要。子の開始・終了や同じ親の再報告は世代を変える理由にならない。
- 登録前のプロジェクト検証には有界IOが必要。保持状態の確認や要求の採用に、Hubの外で行う実I/Oと短い権限検査を使う。確定後の失効と、採用を拒否した要求の効果は区別する。
- 単一状態ファイルで1ペイン1件と全体上限を管理する案を、ペイン単位のファイルと比較する。落ちた利用者の要求がまだ確定処理を所有するとき、次の要求が同じ状態を上書きしない。読取で新しい保管領域を作らない。
- 「別ペイン拒否」はworkspaceとの不整合、別run、または現在ペインを証明しない内側経路を指す。既存の通常ログインはサーバー上のペインを明示指定できる。新しいユーザー間ACLはこの作業の対象に含まれない。
