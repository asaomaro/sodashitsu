# 仕様: native artifact cleanup

## 方針 / 依拠する実物
rootが次のcurrent実物を読み、rgでproducer/consumerを探索済み。
- A1: tools/perf/reference_engine.mjs imports checkOutputBoundary from ../compat/output.mjs、expectedを../compat/terminal/query-metadata-sources.jsonから読む。head/clean/source hashes/bundle/mapを検証し、3sourceから計測専用childを生成する。node sourceは通常性能比較だけ。
- A2: tools/compat/output.mjs checkOutputBoundaryはrealpath/closest ancestor/relativeで参照checkoutへの出力とsymlink aliasを拒否。installOutputsは旧契約capture専用でperformanceから未使用。output.test.mjsにはguard1件とinstaller/capture専用3件。
- A3: tools/compat/terminal/query-metadata-sources.jsonのhead/files/bundle_sha256/map_sha256以外は旧case/oracle等の記録。reference_engine.mjsが実際にtranspileするsourceはMirror.ts/cellPixels.ts/theme.tsの3file。
- A4: tools/compat全tracked26file（capture/check/entries/output/tests、terminal oracle/hash/patch/license/cell-check）。fixtures/contracts4fileとbinary-frames.json/extension-lines.jsonはcrates/scriptsから未参照。fixtures/process/pty/perfはcurrent通常機能で保持。
- A5: docs/compat.mdは現在native拡張hostの資料だがファイル名が古い。docs/migration/contracts.mdは旧台帳の廃止予告。root rgで現行リンクは前者から後者だけ。terminal-core/owned両SODASHITSU/親tasks/progressにpending cleanup記述。gitattributesに削除済みtools/compat用pattern。third_party/vte/LICENSE-xtermは削除したParamsのnoticeで、native lib/ansiは元VTEを出発点に手製normal機能へ変更済み。

## T1 性能測定依存の直接解除
- tools/perf/output_boundary.mjsはA2のcheckOutputBoundaryのみを持つ。未使用installerを移さず旧moduleへのreexport/aliasを作らない。reference_engineは現在moduleを直接importする。
- tools/perf/reference_sources.jsonはschemaVersion1/kind=frozen-terminal-performance-source、head、実際の3files hash、bundle/map hashだけ。rootが固定参照の実bytes/hash/HEAD/cleanを再照合して書く。旧case/oracle/parser契約情報は移さない。
- output_boundary.test.mjsは手製の新規guard試験: 参照root/descendant/symlink既存ancestor/newparent拒否・参照外許可・CLIが参照出力拒否時にdirectoryを作らない。native file関数の移動なので予防試験でありbugfixの負対照は不要。
- reference_engine生成は既存出力をwxで拒否し、同一child/manifestを拒否する既存処理を保持。root frozen参照を変更せず/tmp新規出力に実childを生成、schema2の1pane/empty/history/rich起動/exitを確認する。性能測定や旧一致受入は行わない。

## T2 純削除 / current資料
T1切替後にA4を物理削除、third_party/vte/LICENSE-xtermを撤去。第三者のVTE/alacritty元license/manifestsとhistorical .aidev/docs measurement evidenceは維持。使わないsource hashpatchを新たな一致基盤に作り替えない。現在sourceの根拠はnative-engine workのupstream hash記録/通常source直読とGit差分。

A5の拡張host資料はdocs/extensions-host.mdへ直接renameし、旧廃止予告節は現在performance/current要件へのリンクにする。旧名のredirect/aliasファイルを残さない。廃止台帳docsを削除、gitattributesのtools/compat deadpatternを除去。terminal-core/owned notice/親T3/progressを完了事実へ更新し、親T3を閉じるのは外部smoke/fresh final通過後。

## 検証 / 寿命 / 不変条件
性能sourceは計測入力の出所であり、Rust製品の実行時依存ではない。通常Node JS拡張/必要なVue/Python、VT/UTF8/native Cell/Row/role/予算は変更しない。削除はrootが一覧と参照を確認してから実施。current active crates/scripts/toolsに旧参照なし、allconsumer compile、fmt/node syntax/Python関連tool試験。T1のguard/producer変更はtaskcheck、T2の削除/文書はcross。committed外部14smoke/fresh final、各task local commit、途中pushなし。生成targetをGitへ加えない。

## AC対応
- AC1: 物理削除一覧/current参照監査/全consumer compile/通常受入による確認。
- AC2: guard正負・source実hash/clean・参照不変更・生成child3scenarioの起動/exit。
- AC3: 静的/外部14smoke/独立点検/fresh final/local着地と親T3完了/次server開始を記録。正式OS/製品性能は後続。

## 構造設計の判定
既存性能module間のimport/出所ファイルと純削除のみ。新しい状態所有/実行サービス/永続境界なし。architecture工程は省略し、tasksへ直接進む。数十fileの純削除をT2へ分離し、T1が通常機能を単独検証する。
