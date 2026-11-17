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

## Cross修正: 空/不存在の規約snapshot
- 実regressionはcross-rule-before.log（compiled/named FAILED）。新規約が現れた場合に既存skill readもchangedにする。catalogue保持と検査へ空/不存在probesを接続し、固定候補の存在は本文を読まないmetadata観測で確認する。
- cross-positive.log:44 unit+1 compile-fail pass。追加1 test内の5入力はCodex不存在/空、user engine directory後出現、Claude project/user後出現。記録されたabsenceへの後出しfile/非空化を拒否し、初期読取は正常。
- cross-rule-negative.log:保持guardだけを外してactual build/named failure、exact bytes/SHA復元。関連16は未変更のため重複実行しない。Core合計61 unique（44+1+16）、27 logical negatives /28 mutation variants。cross再点検/正式外部smoke/fresh finalはこれから確定。
- Cross R2修正: cross-quota-before.logの実compiled failureを修正し、45 unit+1 compile-fail pass（cross-positive.log）、fmt pass。private long ancestor rootの9長さを1 testで入力し、sourceのrule guard予約→unused返却でfinite partialと最終課金のroot文字列下限を確認。予約guardのみのcompiled negative/exact復元はcross-quota-negative.log。Core現在62 unique=45+1+related16、28 logical negatives/29 mutation variants。cross 2巡の指摘は最終fresh reviewで解消確認する。
