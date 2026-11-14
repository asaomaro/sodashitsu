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

## D8: 共通persist受入を確認してstore実装へ復帰
- 背景: secure-file-transactionsが84c621eでlocal deliver（numstat記録補正は後続commit）、121 tests/外部9smoke/最終独立review0。未完了の本work T4へ戻る。
- 決定: 公開contract docs/compat.md「共通persistと保存結果」と同work test-result.mdを主担当が確認した。storeは単一OperationPoolを共有し、承認変更はLockLease下で再読込/PreparedWrite/対応lease付きcommitとWriterGateを利用する。
- 理由 / 代替案: IO/lock/取消を重複実装しない。cancel先行なら後続target rename不可、commit先行InProgress/Unknown/Replacedは最新fileと最終resultを追い、起動許可へ倒さない。
- 影響: T4前提を充足。Linux/local/協調Rustの範囲とfsync無し/other OS Unsupported/oldNode混在未保証を継承する。既存smokeは9本なのでT6後は10本へ増やす。未承認の親全体T4/T6は継続。

## D9: root補助fileを64KiBで制限し、原典file/root oracleを追加
- 背景: findGitRootの旧default readFileは.git/configを無制限に読む。designの有限read契約を実IOへ結線するには上限が必要。非UTF8 OS pathも起動許可の鍵へ曖昧に変換しない。
- 決定: root補助fileの各readは65536bytes、超過は読めない補助fileとしてroot探索を続行/非rootにする。canonical OS pathがUTF8でない場合はrootとして採用しない。root path長は原典手書き.lengthのUTF16<=1024を維持する。これはZodのcode point長と区別する。
- 理由 / 代替案: unbounded allocationやreplacement文字の別pathを承認鍵へ使うより、安全側に拒否する。巨大だが有効な.git file（gitdir後の65537空白）は旧root検出/Rust不採用の差を明示試験し、同値達成扱いにしない。
- 影響: capture-configへ原典3modules(projectRoot/workspaceLabel/withTimeout)を型消去で追加し、実tempのfile load32/root13とgitConfigValue10を採取。body変更なし・原本hash記録・元repo/live/stateは不変更。T4対象へcapture/fixtureとstore_commonを追加（同work既存fixtureの拡張）。正常root12ケース/file32/config10は一致。将来hostのエラー表示/再読込設計へ差分を引き継ぐ。

## D10: store APIで時刻と保存結果の責任を明示する
- 背景: 共通Operationは固定persist Errorを持ち、domainのfuture/legacy/limitは別種別。IO errorをdomain payloadに閉じ込めるとTargetEffect/cleanup trackerの付与を失う。
- 決定: WriteOperation/WriteOutcomeでdomain結果をflattenし、InProgressとcancel monitorを保つ。内部liftはPersistence Errorを必ず共通Operationの外側Errorへ戻し、tracker付与後にStoreErrorへ変換する。実rename失敗Unknownをdomain APIで確認する。cloneはWriterGateを共有。
- 理由 / 代替案: future/limit等の未書換え判断と、rename結果不確定を同じ成功にしない。StoreErrorへ元のError本文/pathを入れない。
- 影響: 決定時刻atはhostがUTC clockから取得して引数へ明示し、lock待機前にcaptureする。store内の新runtime/date依存は追加しない。保存schemaの1–40 code pointsを検証し、正常hostは原典同様の固定ISO millisを渡す。legacyの読込/trim方針は不変。生成bytesにも512/128KiB上限を掛け、元実装が書いた後に読めなくなる過大outputは書換え前に拒否する。
- 状態の単一writer: StateStoreの別instance同時writeをsession所有の代替にせず、同じinstanceのcloneを使う。共通poolとbusyをqueued/取消後も実完了まで保持し、session lockの実証は上位hostに残す。ApprovalStoreは別instance間もLockLeaseでread-modify-replaceする。

## D11: 保存先directoryの作成責任を区別する
- 背景: T5点検者が承認/状態でParentDir::openとcreate_privateが異なる理由を質問。rootが原典acquire/writeFileAtomicを直読して回答した（指摘ではなく確認）。
- 決定: 承認は既存sessionRootへlockをcreate-newし、directory自体が無ければ失敗。missing対応は承認fileの欠損。状態は元atomic helperがmkdir recursiveするため新規private directoryを作れる。
- 理由 / 代替案: 原典の責任差を維持する。状態ではpinしたparentにread_atするため準備dirを読込前に作るが、取消でtarget commitは始めず、空準備dirが残り得る共通契約を継承する。
- 影響: 上位session作成が承認directoryを準備する。state-dirを勝手にchmodせず、既存の不適切なowner/modeは共通層が拒否する。

## D12: 共通persistを二重計上せずlocal deliverして続行
- 背景: 本workのT1–T3とT4–T6の間に共通persist別workが入り着地済み。単純なbase..HEAD全体は依存workまで再計上する。
- 決定: delivery_scope.pyで本workのcommit/file集合を固定し、共有fileのbaseは依存work差分だけを3way適用した仮想baseと比較する。独立した末尾追加は元baseへ適用する。Cargo.lockの近接hunkはpackage単位で共通workの追加/削除だけを反映し、既存package変更は拒否する。実index/historyを書換えず、diff numstatとscope JSONを証跡へ残す。
- 理由 / 代替案: 依存workの実装規模を本workの分母へ重複させず、全taskのlocal履歴を保持する。残るapproved metric/state追加行も実diffで照合する。
- 影響: tracker none、remote未設定につき外部issue/default remote照合は省略。途中push/PR/squash/rebaseは行わない。f9bf048/024948b/dc09bc5/c128a94/70253b4/29e437dを保持し、local deliver後は上位hostのJSON正規化/応答境界の未完了作業へ進む。親T4/T6は未完了。
