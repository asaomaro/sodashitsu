# 要件: Rust端末の属性とreverse-wrap互換

## 背景 / 課題
利用者はRust移行の全タスクをfull/autonomous aidev、taskごとのlocal commit、最後にまとめてpushする方針で承認済み。ユーザー判断が要る場合以外は停止しない。charterは無く、親20261114-rust-migrationのUS2/US6・AC5/AC13/AC16、親T3の次の片として進める。依存20261114-terminal-core-adoptionはd7cd8e1で段階受入済み。

現Rust coreは有限入力のstate解析層であり、47case×2width profileでactive診断projectionの38case一致/9case残差を記録している。今回、残差のうちattributes/osc8-link/overline/reverse-wrapの4caseに対応する属性とmodeを原典に合わせる。既存の機能を廃止せず、未成立を固定known-differencesのfalseとして永続的に済ませない。

## 目的 / ゴール
- 端末利用者に必要なblink/overline/link underlineとreverse-wrapの状態がRust側でも保持され、移動/保存復元/通常代替/リサイズで不当に失われない状態。
- 上記4caseの既知差を実際に解消し、拡張した原典入力で状態・解除・組合せ・分割入力の一致を確認できる状態。
- 次工程へ残るquery/metadata/ANSI/live/PTY等を誤って完成扱いせず、比較matrixと未完了台帳が実態に一致する状態。

## ユーザーストーリー
- US1: 利用者として、端末プログラムが指定した属性と後方wrapの動作を維持したい。エージェント画面の文字やcursorの位置が変わると作業を誤るため。（AC1, AC2, AC3）
- US2: 保守者として、独自kernel差分を根拠と更新手順付きで点検したい。依存更新やparser側の解釈変更で端末互換が壊れることを防ぐため。（AC1, AC4, AC5）

## スコープ
### 対象
- frozen原典のattribute/OSC8/cursor backward/reverse-wrapと関連テスト・実parserの契約をrootが直読し、固定oracleを追加する。
- blink/overline/link underlineの状態保持と解除、保存cursorやreset/erase等の関係をRust側で補完する。
- DEC private mode45とbackspace/cursor backward、origin/scroll margin/前後wrap/通常代替/resize等の必要な互換処理。
- 原典比較の既知差更新、split/checkpointと異常系、rootのsource照合とkernel差分監査、release smoke、独立点検、local着地。

### 対象外 / 継続するもの
- 現libraryの有限入力Sessionを無期限live paneへ結線すること。継続資源制御は別workで実装してから接続する。
- 原典の全query/metadata、ANSI snapshot/history serializer、画像/描画/clipboard/IME、PTY/handoff/ConPTY、server/TUI/GUIの実利用結線。
- 稼働server/pane/利用者stateと原典repositoryの変更。実機未検証OS/製品性能を成立済みとすること。

## 機能要件
- F1: 原典での指定/解除/複合SGR・OSC8属性とreverse-wrapの動作をcommit/fileまたはbundle hash/runtime版つき入力/期待値から再現できる。
- F2: 新属性は表示文字の属性として保持し、SGR reset/個別解除・cursor保存復元等を経ても原典の観測に合う。色引数等を属性指定と誤解しない。
- F3: mode45の有効/無効・resetとbackspace等の境界を確認でき、modeを知らないnative behaviorを互換済みとして隠さない。
- F4: 新処理が一括/分割入力、Unicode6/11、resize/通常代替/履歴/checkpoint復元でも宣言範囲の一致を保つ。既存47caseに退行を起こさない。
- F5: 追加依存/owned patchの必要性を調査し、版/license/MSRV/既定native behaviorとopt-in互換の境界、資源/出力上限を維持する。新たな無制限bufferやhost副作用を導入しない。

## 非機能要件 / 制約
- N1: 原典HEAD176b20258b2082fa92b70abebc07e08e3023caefを参照し、現source/liveを変更しない。rootが一次資料照合を行い、独立agentは内部点検に限定する。
- N2: full/autonomousの全工程、上流doccheck/重要taskcheck/cross/独立最終review・修正再review。taskごとlocal commit、途中pushなし、履歴維持。remote未設定。
- N3: fixture/docs/testだけのtaskはcross/finalへまとめる。kernel/parser/state/保存復元はtaskcheckする。修正の回帰testはfix-only負対照とexact bytes復旧を保存する。
- N4: 前workの有限Session/応答64KiB1024件/owned観測8MiBの境界を維持する。新属性の上限・拒否方法に影響があればdesignで具体化する。新たな機能廃止や製品互換条件の緩和が必要なら利用者判断へ戻す。
- N5: 仮想memory/sizeofをRSS削減と呼ばず、正式性能は親T12へ残す。大きなsource importは独自変更と分けて監査し、数十fileの独自実装へ膨らむならdesign/tasksで分割する。

## 完了条件 (受け入れ基準)
- [x] AC1: 原典の追加contract/fixtureがfileまたはbundle/commit/hash/版つきで保存され、全byte再採取一致をrootが確認する。
- [x] AC2: blink/overline/link underlineとreverse-wrapについて、指定・解除・組合せ・reset等の宣言範囲の比較を実Rust stateが通過する。最小4caseを既知差から解消する。
- [x] AC3: 既存47case×2profileに退行が無く、追加caseの一括/分割/checkpoint再生、mode/cursor/属性等の境界を確認できる。残る未成立はcaseと台帳に明示する。
- [x] AC4: 固定依存/owned source/patch/license/既定動作/資源境界を記録し、外部取得・採用理由が一次資料へ辿れる。
- [x] AC5: 必要なworkspace checks、原典比較/異常系/負対照、作業外worktreeの既存13+必要追加smoke、doccheck/taskchecks/cross/独立最終reviewを完了しlocal着地する。親T3を未完了で維持し次の残タスクへ継続する。

## 未確定事項 / 調査
- 原典のblink/overline/link underline、reverse-wrapの正確な状態・消去/保存復元・margin境界。
- vte/alacritty公開APIで補完可能な範囲、追加hook/依存差分と資源/更新保守の最小境界。
- 追加corpusと技術的な分割単位。research後designで決める。

research発火: 複雑な端末mode/外部parser API/原典の属性契約が未確定なため自律的に実施する。
