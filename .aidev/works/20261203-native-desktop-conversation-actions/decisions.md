# 判断の記録

## D1: 利用操作のまとまりでfull/autonomousを継続する
- 背景: 利用者は全移行の自律継続、粗い利用単位、各task commit/pushとmainへの履歴保持mergeを指示した。
- 決定: 会話の専用対象・開始・送信・停止・GTK・結合検証を一つのfull workで扱う。上流はSol medium、実装と内部独立点検はTerra medium、一次照合と実検証/Git/ゲートはrootが担う。
- 理由 / 代替案: server/UIごとの別workや個別ボタン単位では一連の利用完了を表せない。共有状態・所有に関わるためlightにしない。
- 影響: 既存現在形式だけを対象にし、旧Node互換・初回引継ぎは含めない。別worktree通常配布物のsmokeと独立最終review後に統合する。

## D2: 専用bindingをトポロジーと同じ現在保存で確定する
- 背景: 起動/送信にはinstallation→予約runの対応が必要。公開Snapshotにfield追加するとVue/TUIのstrict wireと多数のtyped buildersへ波及し、別ファイルの対応では位相ずれが残る。
- 決定: SessionDocumentのprivate metadataを保存専用の現行encode/decodeでsession.jsonへ含め、公開wireは保つ。通常編集は対応を保持し、専用起動予約と同一保存で置換する。端末UUID/Location/run/engineを記録し、移動したrunは操作不可だが生存中の再開始を抑止する。
- 理由 / 代替案: 原典の型付き専用bindingと先行予約の意図を、Rustの既存トランザクションで満たす。初回移行や旧版形式を読むための処理ではない。current metadataが無ければ未作成とする通常初期値であり、未知shapeは拒否する。
- 影響: 保存比較と失敗後readbackにもmetadataを含める。公開エクスポートから専用のローカル起動権を輸送しない。状態/保存/起動所有をT1の独立点検対象とする。

## D3: 保存と公開形式の分離を構造設計で明示する
- 背景: 既存ownerを再利用する一方、private保存の追加と新しい入力認可、操作受付の寿命をまたぐ。protocol4.5の複雑なデータモデル/境界設計に該当する。
- 決定: architecture工程を実施し、既存処理の再説明は抑えて保存/公開・runtime/WS・GTK/workerの境界を一枚の図と責務表で確定する。
- 理由 / 代替案: 新機能ごとのwork増加ではなく、同じ利用操作の実装を迷わず3tasksに落とすため。既存構造の利用だけを理由に省くと、保存比較や受理後の回収担当が曖昧に残る。
- 影響: architectureの独立内部点検後、tasksへ進める。実装scopeは増やさない。

## D4: 最初の専用操作は直接起動できるnative ELFで証明する
- 背景: 起動を依頼したrunと後から観測したactorを同一視すると、初回観測前のexecやPID再利用を区別できない。既存のlazy Rootは端末rootのexecを許す。rootが実機CLIのsymlink先とformatを読み取り、Codex standaloneとClaude Codeが共にnative ELFであることを確認した（evidence/native-cli-candidates.json、実行なし）。
- 決定: この経路のavailableは直接起動できるClaude/Codexのnative ELFに限定する。script/任意wrapperは利用不可として案内し、推測で起動・採用しない。fork前に選択した実行ファイルのFD/inodeを保持し、reaping前に起動rootのbirthと同じ実行imageを固定する。初回はそのroot自身のfresh観測と手動入力世代0を同じowner境界で照合する。以後も固定物理imageに一致する観測だけを許す。
- 理由 / 代替案: wrapperの完全な起動鎖検証を新規発明するより、現在実機で利用する主要経路を既存PTYの証拠に結ぶ。名前/PIDだけの照合や、後から得た同種actorの自動採用は選ばない。wrapper対応は追加環境として残し、検証済みと主張しない。
- 影響: PTYに専用opt-inのnative起動証拠と純比較APIを追加する。通常PTYの起動/exec許容は維持する。証拠捕捉が失敗した子も通常の所有者が回収し、未証明のactorをReadyにしない。利用可能な種別の判定・起動前検査・利用手順に制限を明示する。

## D5: 所有境界の結線をSol mediumへ、部品と点検をTerra mediumへ振り分ける
- 背景: Terra mediumの2つの担当contextは、それぞれ保存/registry基盤とnative owner/actor proofの下地まで実装し、GET→START→receiptの担当経路を未完了で終了した。一方、範囲を限定したPTY部品はTerraで完了し、rootの56ケースの実検証が通った。
- 決定: 既存所有者をまたぐ結線は、上流調査を行ったSol mediumが担当を継続する。部品・試験ソース・独立点検は引き続きTerra mediumに割り振る。rootは一次照合・実コマンド・Git・ゲートを担う。
- 理由 / 代替案: 同じ大きな担当をTerraへ再委譲し続けても、利用経路の完了へ進まない。工程と複雑度で振り分け、限定された実装で成功しているTerraの利用も継続する。利用者の自律続行指示の範囲で判断する。
- 影響: 台帳は3つの利用操作単位を維持し、内部担当の分割を進捗の完了件数に加算しない。実装contextから独立したcross/最終レビューを省かない。未完成コードはT1受入/進捗率に加算しない。

## D6: 固定actorの未確認時は既存の会話読取りも回収する
- 背景: rootは一時Observingでも同runの既知readerを保つ案を実装者へ示したが、独立T2点検で、その間にrun単位のsource watchが別sourceの本文を表示する経路を確認した。
- 決定: actorを確認できないGETではreaderを停止・joinし、本文を取り下げる。固定actorを再確認した後にsourceの先頭から取得する。actorが確認済みのReady/Unavailable間では同readerを維持する。
- 理由 / 代替案: 再取得の頻度を抑える案より、設計のactor一致と表示世代の条件を優先する。別プロセスのsourceを取り込んだ表示や、未知を一致として扱うことを避ける。
- 影響: T2 coordinatorとfake WSに未確認→回収→再確認の検証を含める。task/workを分割せず、T3実GTKで表示・フォーカスの観測を引き継ぐ。

## D7: 送信時のフォーカス所有を同じ実行の再確認まで保持する
- 背景: T3の実GTKで日本語送信後のFOCUS_AFTER_SENTが失敗した。同じ通常候補に受動的なWS traceだけを加えた診断で、Ready→送信受付→Observing/actorなし→Sent→Readyの順を確認した。receipt時のfocused_widget再判定では、途中で隠したeditorのフォーカス所有を復元できない。
- 決定: 明示sendをキューへ渡せた時点のstamp・draft版とフォーカス意図を保持する。同じ接続/boot/revision/runの一時Observingは意図だけを保留し、確認済みactorとSentと現在の草稿版の一致を待つ。reader停止と旧編集の非表示はD6のまま維持する。ユーザーの別focus、非active、切断、対象交代、新しい操作で取消する。
- 理由 / 代替案: receipt時に見えているwidgetだけで送信時の意図を推定しない。安全のための非表示・再確認と、明示操作に伴うフォーカス復帰を別に持つ。readerの安全条件や試験の期待値を緩めない。
- 影響: T2を再開し、GTKの同じ所有経路とテストを修正して通常配布物で再検証する。追加task/workやtaskcheck R3は作らず、T3・cross・fresh finalへ修正差分を引き継ぐ。修正済み通常候補の成功後、同じ試験で保存済み旧通常候補の狙ったfocus失敗と同じ修正済み候補の再成功を確認する。

## D8: 移動後の所有と本文上限を既存の結合タスクで検証する
- 背景: 実GTKの一巡後にAC4/AC5と証拠を照合し、専用runの実移動後の旧Start/Send/Stopと4096 UTF-8 byte境界に直接対応する動的検証が不足していた。
- 決定: T3内の既存server test moduleへ1本の統合caseを加え、3端末の実Hub/保存・WS/PTY・通常停止/再開始を通す。GTKの新しい草稿保持とPartialの実試験と合わせて受け入れる。
- 理由 / 代替案: 根拠の無いpassや追加のmicrotask/workを作らない。既存のruntimeに実操作を与え、所有・保存・拒否結果を一緒に確認する。
- 影響: 製品codeは変更せず、追加はcfg(test)配下のboundaries.rsだけ。普通candidateの製品入力は変わらず、独立最終reviewと正式smokeへこの区別を引き継ぐ。既存release targetで関連server testsを一度再compileする。
