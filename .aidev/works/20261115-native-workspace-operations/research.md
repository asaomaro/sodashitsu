# 調査: タブ・ペイン操作

## 調査の問い
- Q1: 現在の構造と検証境界は何か。
- Q2: PTY生成/回収と保存は誰が所有するか。
- Q3: 既存製品で閉じる/分割は何を意味するか。互換コードなしで必要な機能を実現できるか。

## 判明した事実
- F1: `crates/domain/src/model.rs` のWorkspace/Tab/Pane/Layoutは現在のschema1で、木は右/下・ratio・split UUIDを持つ。`validate.rs::snapshot/layout` は非空tab/pane、葉との完全一致、焦点/拡大参照、深さ16、全ID一意、0<ratio<1を検査する。
- F2: `crates/domain/src/lib.rs::SessionDocument::new` は全体検証と4MiB予算を満たすimmutable wrapper。public builderを直接変更するだけでは有効状態の証明にならない。
- F3: `crates/server/src/runtime/panes/hub.rs::State::execute/publish` の直列actorが生成・停止・保存を所有する。現行Createはspawn→save→publish→slot登録、Removeは停止/回収→save→publish→slot除去。callerのoneshot切断でもjobを実行する。`mod.rs::Hub::call` は32件queue、authは受入/実行時に確認する。
- F4: `storage.rs::save_domain/work` は単一writer workerでexpected domainを比較し、persist完了後にのみ置換。保存失敗は503相当で、StateFiles::workはclients.fault()へ移る。`hub.rs::Slot::retire` は終了後のterminal/exitを保持し、回収不完了ではfaultへ移る。
- F5: `panes/mod.rs::preflight` は全64pane、cwd/shell絶対path4096bytes。`http.rs::admit/operate/target` は既存auth/Origin/Host/8KiBbody予算とcanonical nonnilUUIDを持つ。新操作はこの境界へ接続できる。
- F6: frozen参照176b202の `packages/server/src/session/SessionModel.ts::splitPane/closePane/closeTabInternal` では新pane側へ焦点、分割/closeでzoom解除、最後のpane→tab→workspace削除、閉じたsplitの兄弟を昇格する。`SessionService.ts::createTab/splitPane` は実spawn失敗時にモデルへcommitしない。Node版の旧formatを読む必要はない。
- F7: 同 `SessionService.ts::closeTab/closePane` には空session自動再生成があるが、現在nativeは空sessionを正常に扱う（`Snapshot::empty`、現行Remove）。本work要件は後者を継続する。

## 影響範囲
native domainの純粋編集、Hub actor、REST router、実runtime試験、current API文書。Vueは既存state_changedを読めるが空間分割UIは後続で実装する。

## 実現性 / リスク
既存構造/所有経路を拡張可能。削除前に候補を検証しないと不正要求で実PTYだけ停止する危険。save失敗時は既存構造/slotを残し、停止済という実際の状態をstatusへ反映する必要がある。生成済handleは保存失敗でもfinishまで所有する。

## 実装アンカー
- A1 `crates/domain/src/model.rs`, `lib.rs::SessionDocument`, `validate.rs::snapshot` — 純粋編集/有効候補。
- A2 `crates/server/src/runtime/panes/hub.rs::State::{execute,publish,launch}`, `mod.rs::Operation` — accepted intent、PTY/保存/通知。
- A3 `crates/server/src/runtime/http.rs::{operate,target,router}` — 認証済current API。
- A4 `crates/server/tests/runtime_panes.rs`, `runtime_stream.rs`（正確な試験filenameはtasks前に確認） — 実HTTP/PTY/再起動fixture。

## 実装時の注意
- 元repo/frozenと稼働環境は読み取りのみ。root/external worktreeのCargo target共有禁止。
- candidateに対する検証を実IO前に行う。PTY生成後に保存が失敗したら回収する。close失敗を未実行と偽らず、残存slotからstatusを返す。
- global focusを他workspaceの背景操作で勝手に移動しない。保存するactive/focusedとglobal focusの整合を同時に保つ。

## designへの申し送り
追加は明示cwd/shellを受け、follow cwdや暗黙fallbackを混ぜない。ratio/zoom/focus/rename/reorderは単独intentで最新stateに適用し、全session置換を公開しない。groupとVue複数paneは別leaf。外部依存変更なし、一次資料は現行repoとfrozenをrootが直読した。
