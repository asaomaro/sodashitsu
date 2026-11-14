# 要件: Rust端末コアの採用比較と状態adapter

## 背景 / 課題
利用者はSodashitsuを機能を維持して軽量化し、全タスクをfull/autonomous aidev・タスク単位local commitで継続するよう指示している。直前のextension controller workは段階受入済み。依存の準備/バイナリcodecが完了した親T3/W1bの最初の片として、本workを選ぶ。現物のcrates/にterminal/ptyはまだ無いことを確認した。charter.mdは無いので、親20261114-rust-migrationのUS2/US6、AC5/AC13/AC16へ紐付ける。

Vue維持でもサーバ/TUIの端末状態処理は必要で、画面の文字だけ合っても再接続・問い合わせ・リサイズの互換性は証明できない。既存責務の入口は親research F4/A6/A7（Mirror.ts、PaneTerminal.ts）。その具体的な契約と候補の成立範囲は今回のresearchで原本を再確認する。

## 目的 / ゴール
- 保守者が、端末コアの採用可否を既存実装との再現可能な比較で判断できる状態。
- 後続のサーバ/TUI移植が、比較済みの端末状態と問い合わせ責務をRust側の境界として利用できる状態。
- 互換未成立・OS未検証・UI未結線を、完成した機能から明確に区別できる状態。

## ユーザーストーリー
- US1: 端末利用者として、再接続やリサイズで文字/履歴/カーソル/モードを失いたくない。なぜなら、実行中エージェントの表示や操作が壊れると作業を継続できないから。（AC1, AC2, AC3）
- US2: 移植担当者として、採用候補の差と対処を固定入力で確認したい。なぜなら、汎用parserが既存の全端末契約を満たすと推測して後の統合を壊したくないから。（AC1, AC3, AC4）
- US3: 基盤保守者として、有限の資源と再現可能な起動確認を持つ端末層を使いたい。なぜなら、基盤の負荷削減と障害切分けを両立したいから。（AC4, AC5, AC6）

## スコープ
### 対象
- frozen原典のMirror/PaneTerminalと関係テストから、状態・snapshot/再投入・履歴/wrap・Unicode幅・通常/代替画面・resize/reset・モード・title/cwd/progress・問い合わせ応答の契約を調べ、比較入力と出力を固定する。
- 親設計の候補を採用試験し、既存の何を満たすか、何にadapter/別workが必要かを実行証拠で示す。
- 比較結果に基づくRust端末状態の再利用可能な境界と、実際に動く最小adapter、standaloneの比較/起動確認。
- 画像等の拡張制御列、応答の送信主体、保存と再接続の責務を台帳化し、未成立を黙って廃止しない。
- version/feature/MSRV/license/OS前提と資源上限・比較条件を設計前に確認し記録する。

### 対象外
- 実利用サーバ/稼働PTY/利用者stateの停止・変更、旧プロセスのfdを引き取る試験。
- PTY spawn/adopt/子孫終了/ConPTY/更新handoffの実装。親T3の別片で扱う。
- 製品server/Vue/TUIの結線、キーボード/IME/clipboard/ファイル/画像操作UIの置換。既存Vueを維持し、必要な端末状態契約を落とさない。
- native GUI/WebView/音声Pythonの変更、formalな製品全体性能の達成判定、OS実機が無いのに検証済みとすること。

## 機能要件
- F1: 原典commit/file hash/runtime/dependency版を持つ固定入力/期待値があり、採取はrootが行い、実行中serverやpaneに依存しない。
- F2: 同じ入力を一括/分割して与えた結果、resize/reset/通常と代替の切替、Unicode/属性/カーソル/履歴等の差を比較できる。
- F3: snapshotは文字列の一致だけでなく再投入後の状態を比較でき、問い合わせ応答は表示文字と区別して観測できる。応答を送る主体の違いも試験で示す。
- F4: Rust adapterが公表する機能は実装と一致し、差をadapterで補ったのか、候補を不採用としたのか、後続に残すのかをケース単位で辿れる。
- F5: 不正/過大/分割入力、寸法/履歴/出力の上限、途中失敗時の状態と資源の扱いを確認できる。
- F6: Node原典との比較は開発用であり、採用するRust端末層の常駐実行にNodeを必要としない。standalone成果物の起動確認が終了コードで判定できる。

## 非機能要件 / 制約
- N1: full/autonomousの要件→調査→設計→必要な構造設計→task→実装→test→独立review→local着地を使う。重要taskはtaskcheck、fixture/docsはcross/finalへ集約、taskごとlocal commit。pushは全体完了時、履歴は維持する。
- N2: sourceは/workspaces/sodashitsu-main-live-assistant-agentsの固定HEAD176b20258b2082fa92b70abebc07e08e3023caef。原典/現行workspace/live/stateへ書かない。比較は独立temp、候補API/版は一次資料で確認し固定する。
- N3: 未確認の画面機能を完成扱いせず、画像/絵文字/Unicode/問い合わせ等の差を隠さない。上限と失敗方法の具体値は既存契約と採用試験を調査しdesignで決めてから実装する。
- N4: 合成parserベンチと製品のRSS/CPU削減を混同しない。採取対象/回数/入力/条件を明示し、formal比較は親T12へ残す。
- N5: 数十製品fileを超える見込みならdesign/tasksで分割する。新たな機能廃止/互換条件の緩和が必要なら利用者判断へ戻し、それ以外の技術選択は承認済み方針の中で進める。

## 完了条件 (受け入れ基準)
- [ ] AC1: 原典の責務/契約と固定fixtureがfile/commit/hash/版つきで保存され、再採取が全bytes比較で確認できる。
- [ ] AC2: Rust adapterの入力・状態観測・resize/reset・snapshot/再投入・問い合わせ境界が実際に動き、宣言した範囲の比較が自動実行できる。
- [ ] AC3: Unicode/属性/履歴/wrap/通常と代替/モード/分割入力/問い合わせ等の差がケース単位で判定され、採用機能の不一致は解消する。非採用/後続項目は未成立と明記し、失敗を成功のstubで隠さない。
- [ ] AC4: 候補の採否理由、固定依存/MSRV/license/OS条件、有限資源/失敗方法/未検証matrixがあり、技術採用が証拠から辿れる。親T3全体はOS/PTY等の残りを満たすまで未完了のまま。
- [ ] AC5: 変更に必要なworkspace checks、原典比較、作業外worktreeでの既存smokeと追加standalone smoke、異常系/必要な負対照が通る。
- [ ] AC6: 上流doccheck/必要taskchecks/cross/独立最終reviewと修正再reviewを完了し、成果・制約・次の未完了taskを台帳へ戻してlocal commitを保つ。

## 未確定事項 / 調査が必要な点
- 既存snapshot/問い合わせ/特殊制御列の完全な契約と、候補が公開する状態/serializer/Unicode幅の相違。
- 可変寸法/履歴/入力と出力の上限、追加allocation/処理量、依存featureとOSビルド条件。
- 採用する機能範囲とadapter補完量。researchで事実を集め、designで具体化する。利用者に機能廃止を選ばせる前に、維持可能な実装を調べる。

research推奨: 外部crate/既存端末の複雑な責務/互換と資源制約が未確定で、実装前の一次資料と原典検証が必要。
