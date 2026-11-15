# 調査: native端末幅

## root実装アンカー / 事実
- A1: crates/terminal/src/lib.rs::WidthProfile/Config/new_with_context_and_roleとsrc/widths.rs。Unicode6/11の固定tableと2つの選択、kernel callback設定。third_party/alacritty_terminal/src/term/mod.rsのcompatibility_width field/default/setterとHandler::input。callback未指定時の既定は既存unicode_width::UnicodeWidthChar::width。通常のzero-width合成/全角spacer処理はそのまま使える。rootがactual sourceを直読。新依存不要。
- A2: terminal/tests/compat.rsは133caseの旧query-metadata/known-differencesと幅profile一致、response_role.rsの前4試験は通常役割/予算、最後は133case旧oracle。examples/terminal_smoke.rsは2profile選択と固定旧pixel/metadata期待値。旧一致を削除しnative手製入力/期待値とsplit/checkpoint/normal/alternate/history/role/budgetへ。queries.rs/kernel_compat.rs/lib metadata等の旧matrix整理は次leaf、当leaf受入として実行しない（allconsumer compileは行う）。
- A3: examples/engine_memory.rsはpane/profile/stateの3引数とschemaVersion1/profileのready、tools/perf/terminal_engine_memory.pyがNode referenceとcandidate両方へ渡す。tools/perf/reference_engine.mjsは独立Node測定の6/11選択。tools/perf/compare_cells.pyも共有run_trialと3引数で古いRustartifactを起動する。test_terminal_engine_memory.pyはready/run_trial/collector/cleanup/statisticsを試験する。root全consumerをrg確認、各actualの該当sourceを直読。
- A4: tools/compat/terminal/{widths.json,width-license.json,capture-widths.mjs}は幅専用artifact。widths.rs削除後に不要。LICENSE-xtermは他VTEのparameter契約でも使用中なのでまだ消さない。third_party/alacritty_terminal/SODASHITSU.mdのoriginal-width説明とcurrent docs terminal-core/migration terminal-engine-memory/progress、親tasksを同期する。vendor source旧hash/patchと他toolsの整理は親T3の残り。
- A5: compact Cellはthird_party/alacritty_terminal/src/term/cell.rsとcell/storage.rsのunionで16byte。幅とは独立で変更しない。通常roleもOwner/Replicaという応答所有の意味で、Replica11という旧幅とは異なるため残す。

## 変更境界 / 実装時注意
profileを別名enumへ変えるだけにはしない。kernel hook自体も削除。全consumerを同時更新しbridgeなし。probe現行handshakeはversion2へ直接更新、candidateはwidthSource=unicode-width・profileなし、Node referenceだけprofileを持つ。paired Rust比較は両方native current probeで、旧schema1のbinary受理を要求しない。過去測定結果/証跡は履歴のまま。

## 未完了の範囲
xterm state/query/parser/metadata quirks、take_native_responses aliasと旧tools/台帳全体は次leaf。文字幅変更は正常機能変更としてnative試験で検証し、旧byte一致を受入にしない。Cell圧縮/通常VT/応答所有/finite admissionは維持。正式製品PSS/OS/稼働serverは本probeで検証しない。
