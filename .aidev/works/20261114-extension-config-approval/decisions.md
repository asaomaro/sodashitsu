# 決定記録

## D1: 設定と承認の境界を次のW2a単位にする
- 背景: 受信処理は着地したが、設定済み拡張を動かすための承認/保存境界が未移植。
- 決定: 全体W2aの設定解析/安全な読込/承認fingerprint/承認記録と無効状態の保存をfull autonomousで移植する。
- 理由 / 代替案: 承認を抜いた起動controllerを先に作らず、入力と安全の根拠を固定する。
- 影響: 基点af0e820。task別local commit、途中pushなし、履歴保持、work完了後も継続。実repo/live/stateは触らない。初回Linux/WSL2で検証し、他OS最終要件は保持する。

## D2: commit前取消と確定中を区別する
- 背景: 原典のatomicTimeoutProbeでtimeout後の承認保存を再現した。開始済みFS syscallは取り消せない。
- 決定: prepare/cancelled/committing/doneの原子的な状態でcommit権を1度だけ取る。期限/取消がprepareを取れば以後rename不可。commitが先ならInProgressで完了を追え、取消成功/保存なしとは返さない。
- 理由 / 代替案: 外側futureを捨てるだけでは遅延書込みが残る。hard deadlineと開始済syscallの完全取消を同時保証しない。
- 影響: 共通persist層とstore APIに明示outcomeを設け、上位controllerは結果/最新recordを確認してから起動する。bounded worker/busyは実完了まで保持する。

## D3: 非ISO日時の自動間引きでは既存記録を保持する
- 背景: 原典at schemaは任意1–40 UTF16で、256超のtrimに環境依存localeCompareを使う。ICU4Xは孤立surrogate順が違いOS ICUもversion違い。
- 決定: 読込/lookup/明示revokeはこのlegacy文字列を保持する。256超の自動trimで非ISO atを比較する必要がある場合はLegacyOrderingRequiredを明示し書換えず返す。通常storeが生成するISO timestampはUTF16順で原典に一致する。
- 理由 / 代替案: Node backendを追加せず、同等でないcollationで既存承認を黙って削除しない。完全任意atのlocale順同等はこのsliceで未検証として残す。
- 影響: requirements/design/testに制約を明記し、全体T4/T12で実在データと最終互換範囲を確認する。中間workを全体完了へ読み替えない。

## D5: Zodのcode point長と手書きUTF16長を区別
- 背景: 基本ASCII157caseでは見えなかった長さ差をemoji追加oracleで検出。Zod4.6.5 checks/utilの一次実装を確認した。
- 決定: 設定/保存schemaのstring min/maxはcode points、request headerやroot/logの手書きlengthはUTF16。UTF16保有/escapeは変更しない。
- 理由 / 代替案: 一律UTF16上限にすると旧環境で有効なemoji設定を拒否する。
- 影響: 初稿researchの長さ断定を追加記録で訂正し、design/requirementsを更新。追加20edgeCasesで区別を検証。

## D6: 補助APIの入力不変条件とretention対象を明記
- 背景: taskcheck中にstate setterの長さ制約とD3の対象stampについてrootへ一次事実の質問があった。指摘件数は0。
- 決定: 旧setDisabledに直接の長さ検査はなく、旧file schemaはZod codepoint160。新plan_setには同じfile制約のInvalidKey guardを追加し、書いた直後に読めないstateを作らない。通常instance keyはASCII最大137で影響なし。D3はUTF16 maxで選んだ比較用stampだけが対象、選ばれない非ISO atは保持したまま通常比較する。
- 理由 / 代替案: 不要なAPI上の入力差を隠さず、元のstamp選択とlocale比較を混同しない。
- 影響: 混在atを原典で追加採取して検証し文書表現を明確化。Zod prototype strict branchもrootで追加確認し、unplanned lookup累計は3（Scope再利用/Zod長さ/Zod strict branch）。

## D7: T4の前に共通persistを別workで着地させる
- 背景: T1–T3をf9bf048/024948b/dc09bc5でlocal commitした。T4以降はcommon IO/operation契約が前提で、このworkは未deliver。
- 決定: secure-file-transactionsを独立full/autonomous workとして進め、完了後に本workへ戻る。
- 理由 / 代替案: persistは単独で検証/再利用でき、全体を数十ファイルの単一reviewへまとめない。schema側へIOを重複させない。
- 影響: common側は既着地input-runtimeに依存し、本workの未deliverに循環依存させない。本workのT4前提/親T4未完了を維持し、返ってきたpublic契約と証跡をrootが確認する。
