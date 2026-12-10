# レビュー — 作業場所の整理

## 上流文書点検

- requirements R1: fresh Terra medium、requirements.mdのみ内部一貫性。CHECK: ok / FINDINGS: 0。

- design R1: fresh Terra medium、designのみ内部一貫性。CHECK: findings / FINDINGS: 2。
  - [must] 成功応答はstatus/result/target_idだけだが「応答のIDと種類を依頼内容に照合」とあり操作種別が曖昧。wire定義と照合を揃える。`design.md:53` [conv:-]
  - [should] 根拠にfile:lineのみでsymbolなしと指摘。`design.md:21–25` [conv:-]
  - root判断: SHOULDは不採用。skill/protocolは`file:line`またはsymbolを根拠として許容し、既存本文に行番号の根拠がある。追加symbolを必須とする規約はない。MUSTは明確化する。

- design R2: 受理した成功応答op/UUID照合の明確化だけを独立再点検。CHECK: ok / FINDINGS: 0。design coverage11/11。

- tasks R1: fresh Terra medium、tasks.mdのみ内部一貫性。CHECK: ok / FINDINGS: 0。coverage11/11、3tasks/対象3、依存T1→T2→T3。

## タスク点検ログ

未実施。

- T1 R1: fresh Terra medium、共有domain/protocol/HTTP/ownerの正確性・規約適合。CHECK: findings / FINDINGS: 1。
  - [should] create_groupはversion nibbleだけ確認するのでnon-RFC variantの`00000000-0000-4000-0000-000000000001`をUUIDv4として受け入れる。variantも確認する。`crates/domain/src/workspace_organization.rs:101` [conv:-]
  - root: actual regression REDを追加してから新規group生成だけを修正する。実行中のT1 gateのsourceは変えず終了を待つ。

- T1 R2: R1のUUID variant修正と、実失敗を記録してから直したlogout/save待ち合わせfixtureの差分・影響を独立再点検。CHECK: ok / FINDINGS: 0。rootの修正後domain3/失効ケース1が成功。T1 unique9、fmt check成功、receipt workspace-organization-t1-fixes-green-v1 exit0/290.802秒。

- T2 R1: 独立点検（CLI 2件・TUI 7件、Web は `20261205-native-web-design-parity` の採用 Vue へ統合済みのため旧再構成 UI の未コミット WIP 2 件を整理）。CHECK: findings / FINDINGS: 4。
  - [must] `crates/tui/src/view/tab/workspace_organization.rs:86,114,119` — 終了時に `suspend_for_switch()` を呼ばず `decoder.overlay` が `TabManagementRename` のまま残る / 対応: `recover_workspace_management` 先頭で `self.suspend_for_switch().await?` を呼ぶよう修正。 [conv:-]
  - [must] `crates/tui/src/view/tab/workspace_organization.rs:105,118-138` — `Mode::Confirm` で `TabManagementClose` へ切替せず単一物理 `y` 検査・送信中キー遮断が不足 / 対応: `current_overlay` で `TabManagementClose`/`TabManagementRename` を切替、`single_key` を強制、送信前に `suspend_for_switch()` し完了後に `tab_management_keys.clear()`＋`break`。 [conv:-]
  - [should] `crates/sodactl/src/workspace/organize.rs:120,131,157` — 認証拒否が exit 1（`ServerRejected`）かつ `json::parse` 経由でない / 対応: `sodashitsu_protocol::json::parse`（`Limits { 4096, 4096, 4, 16 }`）へ変更し認証系は `client::unauthorized().into()`（exit 3）。 [conv:-]
  - [should] `crates/tui/src/view/tab.rs:548-555` — `WorkspaceOrganize` 非対応時に `tab_management::UNAVAILABLE` を出していた / 対応: `workspace` 分岐へ追加。 [conv:-]
- T2 R2: 上記 4 件の修正解消を確認。`json::parse` の `Limits` 引数補完（FINDINGS: 1）を即時反映し `sodactl workspace::` 16 件・`sodashitsu-tui --lib workspace_organization` 4 件・Web 3 files / 16 件が全 PASS（`Limits` 補完の最終確認は fresh final へ継承）。

- cross R1: 独立点検（`scripts/smoke_workspace_organization.py`・`.aidev/config.yml`・`docs/{sodactl,tui,web}.md`）。CHECK: findings / FINDINGS: 5（ハイフン付きサブコマンド名・トップレベル JSON・`docs/sodactl.md` 整合・`start_server` `expect_token` 分離・`move-group`/`expand-group`/unassign 追加）。
- cross R2: 上記 5 件すべての修正を確認。CHECK: ok / FINDINGS: 0。

## 最終独立レビュー

- Round 1（fresh final）: 判定 **approve**（`MUST: 0 / SHOULD: 0 / NIT: 1`）。AC1〜AC6・AC-I1〜AC-I5（`aidev coverage` 11/11 100%）、T2 R2 `Limits` 修正（`organize.rs:287-296`）、CLI 認証 exit 3・削除確認、TUI overlay 解除・確認隔離、および正式 smoke 4/4 本（CLI・TUI `Ctrl+B U`→`Esc`→実 PTY 復帰・再起動永続化・Web 埋込・graph CLI）を確認。
- [nit][conv:-] `crates/tui/src/connection/workspace_organization.rs:7-11` — `HttpError` 判定で `json::parse` 済み `Value` があるが `Reply` だけ `serde_json::from_slice` で再 parse している（4096B ローカル境界内の軽微 nit）。
