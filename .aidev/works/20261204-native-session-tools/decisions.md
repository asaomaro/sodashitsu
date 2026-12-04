# 決定記録

## D1 — 会話別のメモ・ToDo を一つの full/autonomous work とする

- 背景：親 T9.04 の残件には、移行元に存在する会話別メモと ToDo の通常操作がある。固定参照 `176b2025` の `SessionNotes.ts`、`AgentTodos.ts`、`SessionToolsWindow.vue`、`SessionToolsDialog.ts`、`sessionTools.ts` の利用範囲を判断材料とする。
- 決定：現行の会話報告を持つ Linux ローカルペインを対象に、Web・両通常端末版の画面と通常 CLI まで同じ work で扱う。会話選択、取得、画面操作と保存・失効がつながるため、full/autonomous で進める。
- 理由 / 代替案：画面や API ごとに分けると、それ単独では利用者がメモを保存し、読むところまで確認できない。会話別メモはプロジェクト固定を必要とせず、固定先の作業メモとは保存・取得範囲が異なる。起動プロバイダーや別マシン中継は、それぞれ独立した利用条件と検証がある。
- 影響：データの帰属・保存、画面と CLI、正式検証を work 内で扱う。現在の報告種別で検証し、旧版互換や追加起動プロバイダーを持ち込まない。受け入れた操作だけを親進捗の現況へ記録し、残る条件がある段階を加点しない。

## D2 — 画面操作と保存・記録の境界を research で確認する

- 背景：公開する画面に読み取り、編集中の下書き、確定済みか不明な保存結果が共存する。ToDo の根拠となる記録は報告種別と形式に依存する。
- 決定：要件では利用結果と保護条件を定める。記録ソースと認証・run の検査点、画面の入口とモーダル操作、永続化や読取の既存パターンを調べて設計する。
- 理由 / 代替案：移行元の形式や数値を先に固定すると、現行版の所有・保存の仕組みと整合しない可能性がある。同じ種別でも根拠となる記録が読める範囲を確認する必要がある。
- 影響：一次ソース・依存の照合、工程状態と実行の記録は root が担当する。上流の要件は利用経路と合否に絞り、API、具体的な上限、既存部品の再利用方法は以降の工程で決める。

## D3 — 報告版を固定し、受理済みの保存は現行認証セッションが所有する

- 背景：会話 ID の一致だけでは A→B→A と交代した間の旧要求を区別できない。ソケットを保存処理の所有者にすると、確定前に応答待ちを中断した利用者が保存の成否を見誤る。
- 決定：画面が保持する対象に Hub の報告版を含める。変更枠に受理した後は `BindingScope::publish_report_for_session` で実 rename を包み、同じ report と認証セッションの有効性を置換まで守る。接続失効は元の応答の公開を止める。結果不明の場合は既存値を再取得し、下書きや送信内容を保ったまま利用者が比較できるようにする。
- 理由 / 代替案：`commit_with_final_check` の確認直後と rename の間にも交代はあり得る。現行の publication と `TargetEffect` で保護と成否の区別ができるため、別の所有基盤、永続 receipt、操作再送の仕組みを追加する必要はない。
- 影響：状態保存の変更枠を1件に、一覧は既存1MiBフレーム内に設計し、一覧全体の検索に追加のページ管理を要しない。通常画面は既存 source watch の registry を共有し、自ペインの大きな JSON 応答は二つの読取操作に限定する。新しい構造設計に分けず既存境界の拡張としてタスク化する。

## D4 — タスク点検の上限後の小修正は最終レビューへ明示して渡す

- T1のR2で、置換対象が完了通知の待機queueにあるときの容量判定が残った。rootが同IDの待機通知を置換対象へ含める修正と、容量・旧通知除去を確認する限定ケースを追加した。
- taskcheckを3回へ増やさず、T1の限定試験で確認し、work全体のfresh独立最終レビューでこの修正差分の再確認を必須とする。T1の点検結果を指摘0と偽らず、R1計2/R2計1をそのまま残す。最終で未解消があればcodingへ戻す。

## D5 — 実装で確定したクライアント検証と共有型の補正

- CLI担当から、ReportRefとNoteのUUID Deserializeが正規形以外も受理する点を指摘された。新規wireの既定契約に合わせ、既存parse_idを使うフィールド単位のDeserializeへ変更し、sourceとnoteの非正規形を拒否する試験を追加。T1の保存や権限構造は変更しないが、T2で共有DTOを補正した1件としてunplanned lookupに記録する。新たな移行・互換処理ではない。
- 現在Web依存にはVue component用DOM単体harnessがない。新しい検証基盤を導入するためのstate抽出は行わず、decoderはVitest、コンポーネントのdraft・遅延応答・source交代とfocusはT3の実served browserで観測する。正式検証で閉じるまでは未受入のままとする。

- T2のVitest新規ファイルの置き場所はresearchのアンカーに足りず、最初の実行が対象0件で停止した。既存 `tests/*.test.ts` に配置してimportを補正し、設定や新しいharnessを作らず復旧する。共有UUID parserの補正と合わせ、codingのunplanned_lookupsは2件として残す。

## D6 — Nativeの二つの通常起動経路を正確に確認する

- T3からclassic/modern設定が存在しないとの報告を受け、rootが過去の通常TUI受入と実fixtureを照合した。実在する対象は引数なしと明示state-dir起動であり、「描画様式」という本workの記述は誤りだった。
- ACの対象を増やさず、同じ二つの通常起動経路へ表現を訂正する。新しい描画モード・設定を作らず、P7と正式fixtureでこの二経路を確認する。T2のUUID補正・Vitest配置と合わせcodingのunplanned_lookupsを3件として残し、最終レビューでも訂正の妥当性を確認する。

## D7 — 通信不明後は同じ対象を明示して新接続から照合する

- T3担当の静的なfixture照合で、Clientのタイムアウトが接続世代を閉じるため、旧接続に固定したmodalの再読込が使えないことが分かった。この段階で実行した失敗とは主張しない。
- Webに、明示の再読込だけが現在の認証済み接続で元workspace/pane/runとkind/sessionを再確認する経路を追加。旧要求の成否・書込権限は復活させず、元draftと不明操作の控えを保持する。現在の一覧を得ても利用者の「現在の一覧を使う」まではreadonlyとし、別の対象へは照合しない。
- 最終差分の独立再確認と、実served browserで応答欠落→結果不明→再接続/照合→自動再送なしの正式検証を必須にする。T1 ready通知置換、T2削除操作の控えと合わせ、taskcheck上限後に残す明示的なfresh最終レビュー対象。

## D8 — required入力とサーバー認証拒否を別の実CLIケースにする

正式v1の失敗は、fixtureがSODA_SESSIONを省略したときの終了2と、サーバーに拒否されたときの終了3を混同していた。rootが共通CLI `client::secret` を一次照合し、欠落2/形式の正しい未登録secret3を別々に確認する。新機能専用の認証例外や共通CLIの規約変更は作らない。unexpected lookupを4件として記録し、固定binaryは再buildしない。

## D9 — 本文編集の実TTYで保存状態を常に表示する

正式v2は実際の本文編集viewportに保存状態が表示されない製品不具合を発見した。既存rendererは本文専用表示時に通常rowsを省くため、保存状態を常時見える見出しへ置き、元pane/runを短いIDで表示する。rootは通常rowsも同じstatus helperを使うよう揃え、unknown/retiredをSavedと誤表示しない。確認noticeは別に維持する。v1のfixture認証条件修正とは独立した不具合であり、同じ箇所の再発ではない。描画試験と実TTYの同一操作を通してから受け入れる。taskcheck/cross上限後なので、この修正の独立再確認はfresh最終レビューに明示する。

## デバッグ D1: test_defect / retry（test round 1・2026-12-04T19:22:39Z）
- 根本原因: 本文focusではeditorのみ描画するため、削除後も本文focusのままSearchを待つfixtureが停止する。固定ヘッダーや新規draftのSavedは削除完了を証明しない
- 修正方針: 実TTYで本文からTabを用いSearchへ移動し、pending中入力破棄を考慮した画面同期で削除後一覧を確認する。以降の本文入力期待もeditor表示に合わせる
- 確認方法: 同じ固定candidate-v2で正式session-tools smokeを実行し、削除取消・確定後一覧・新規保存・検索・通常入力復帰を実描画で確認
- 確度: high
- 次の行動: retry

## デバッグ D2: test の原因究明を省いた（2026-12-04T19:25:02Z）
- 背景: test の差し戻しが 4 回（上限 3）。
- 決定: 原因究明（aidev debug start）の委譲を省いた。
- 理由: 原因は既存ACK前の入力破棄とfixtureの単発送信。tab.rsのacknowledged照合、既存smoke_terminal_tab_management.py::fenceとagent_namesのready手順、今回fixture冒頭の同じ同期をrootで照合済み。通常ヘッダー描画だけでは入力受付を証明しないため、同じ私有actorへの無害marker往復を限定期限で再試行し描画と受信を確認する。製品は変更しない

## デバッグ D3: test_defect / retry（test round 2・2026-12-04T19:28:31Z）
- 根本原因: Copilot fixtureは通常ファイルをstdinへ渡していたが、既存report-hookはFIFO以外を読まず正常終了するため報告が存在しない。隔離raw WSはagent_not_foundで一致
- 修正方針: Copilot hookの入力をpipeで渡し、current sourceのkind/sessionを確認してから未対応ToDoを実CLIで確認する
- 確認方法: 同じ固定candidate-v2の正式smokeでCopilot未対応・両TTY・再起動・WSS・served browserを確認
- 確度: high
- 次の行動: retry

## デバッグ D4: test の原因究明を省いた（2026-12-04T19:30:22Z）
- 背景: test の差し戻しが 6 回（上限 3）。
- 決定: 原因究明（aidev debug start）の委譲を省いた。
- 理由: 生出力のstrict mode violationで閉じるが照合用の内容を閉じるにも一致すると特定済み。DOMの別二操作を曖昧な部分一致で選んだfixtureの誤り。完全一致のlocatorに揃え、製品や完了期待を変えない
