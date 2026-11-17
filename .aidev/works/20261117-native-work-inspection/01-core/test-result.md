# Core検証（進行中）

## T1: strict DTOとmetadata
- `cargo test -p sodashitsu-work-inspection --lib`: 13 unique tests pass（t1-positive.log）。fmt check pass（t1-fmt.log）。fixture文字列だけ、実HOME/config/資格情報/プロセスを読まない。
- 重要guardのlogical negative 9件。t1-negative.logの8件はprimitive型/duplicate YAML/node budget/skill bytes/ancestor bound/actual hash/unknown field/duplicate-safe JSON parser、t1-uuid-negative.logはreview修正の異なる実体ID衝突。全てactual compiled、対応named FAILED、source exact bytes/SHA復元。変更中は別編集/build/review無し。負対照のfiltered testsはuniqueへ加算しない。
- 初期compile/test仮定の失敗はt1-initial.log/t1-tag-assumption.log/t1-frontmatter-assumption.logに保持し、負対照へ加算しない。T2/T3、actual認証/HTTP/served Vue、全体smokeは未実施。

## T2: fixed sources/readonly catalogue（独立再点検中）
- `cargo test -p sodashitsu-work-inspection --lib`: 32 unique pass（既存T1 13+新19、t2-positive.log）。`--doc`: Catalogue非Deserializeのcompile-fail 1 pass（t2-doc.log）。`cargo test -p sodashitsu-workspace-files --lib`: related16 pass（t2-related.log）。fmt check pass。
- t2-negative.logの最初10 variantとt2-negative-followup.logの2 variantはactual compile/named FAILED/exact source restoration。12 mutation variants / 11 logical policies（Codex/Claudeのno-fallbackは同じpolicyの2分岐）。lowered descriptor cap、no-fallback、physical PJ identity、parent chain、file metadata、rule priority、Git boundary、dedupe、logical retained byte cap、soft cutoff、no-follow NotADirectory分類を確認。
- 初回soft-cutoff変異はsurvivor（exit0）で負対照に加算しない。directory列挙側のcutoffでもskills空になったため、固定規約もfixtureへ入れてrules空をassertし、規約読取に対するsoft guardを観測するtestへ補強。followupではactual named failure、exact復元、その後32件pass。
- 初回のsource alias診断分類（Linux ENOTDIR）とexplicit invalid engineがdefaultへfallbackするcaseは実失敗を保持（t2-initial.log/t2-invalid-engine-before.log）。対応guard/分岐だけを戻した負対照にも失敗が出ることを確認。
- FSはprivate PJ/HOME/engine/admin fixtureだけ。configured root alias許容/child alias拒否、同名併存/物理dedupe、Claude/Codex/ancestor priority、inert command/resource、UTF8/hardlink、不正metadata、サイズ/列挙/depth/保持上限、取消、source/PJ/nearestGit/priority変更を確認。T3とactual auth/HTTP/UI/最終smokeは未実施。
- R1修正後: 通常33 unique pass（T1 13+T2 20）、compile-fail1/related16は変更無し。相対path順とquota採用の実fixtureを追加し、修正前のcompiled/named failureとguard-only negative/exact復元をt2-order-before.log/t2-order-negative.logに保持。T2累計13 mutation variants /12 logical policies。重複再実行や初回survivorは加算しない。

## T3: selected body/resource
- `cargo test -p sodashitsu-work-inspection`:43 unit+1 compile-fail pass（t3-positive.log）、fmt pass（t3-fmt.log）。新10 testsはlisted ID/固定rule/body/resource/hash、境界/link/hardlink/UTF8/NUL/byte/empty、読取後のPJ/優先/skill変更とold ID、正当なresource更新をprivate FSで確認。
- t3-negative.log:5 guard negativesはactual compile/named FAILED/exact bytes+SHA復元。最後のphysical currentness、listed SKILL actual hash、ruleのresource拒否、skill内relative containment、listed UUIDのみ。復元後43+1 pass、warning無し。T3 R1独立taskcheck0。
- Core全体は43 unit+compile-fail1+related workspace-files lib16=60 unique。logical negativesはT1 9+T2 12+T3 5=26（T2のCodex/Claude二分岐を含むmutation variantsは計27）。cross/正式外部smoke/fresh finalをこれから確定する。
