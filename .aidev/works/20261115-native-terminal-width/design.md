# 設計: 単一native文字幅

## 方針 / 根拠
research A1–A5で幅table/明示callbackが独立していることと全consumerをroot確認済み。WidthProfile/Config.width/widths moduleとkernel callback field/default/setterを削除し、Handler::inputは通常c.width()へ戻す。残るcompatibility_extensions/query modeはここでは変更せず次leaf。compact Cell/Row/flags/通常zero-width/wide処理は触らない。

## public構造 / state
Configはcols/rows/scrollback/limitsだけ、旧幅APIやaliasなし。checkpointは内部journalとConfigを持つので単一幅で復元し、保存互換readerは追加しない。Owner/Replicaは幅と無関係の応答所有なので保持する。

## 試験 / consumer
A2の旧width table/query matrix試験を削除し、手製native_width試験を作る。ASCII・結合e+acute・漢字・現行emojiのセル/幅/cursor、分割feed、RIS/resize/checkpoint、両buffer/history、限界とCell16byteを確認。response_roleの正常4試験を幅loopなしで維持、旧133case関数を手製state/split/owner-replica比較へ。terminal_smokeはnative文字/両buffer/history/resize/checkpoint/reset・通常CSI問い合わせとReplica抑制を確認し、旧pixel/metadata quirks一致を受入にしない。

## 性能probeの直接更新
A3を同時更新。Rust engine_memoryはpanes/stateの2引数だけ、schemaVersion2/widthSource:unicode-widthを出しprofileを出さない。Node reference readyもschemaVersion2へ更新し、6/11は参考Node測定だけの選択として維持する。shared validate_readyはversion2を要求し、candidateはwidthSourceとprofile不存在、referenceは指定profileを検査する。旧handshake fallbackなし。

terminal_engine_memoryのtrial分類profileは比較先Nodeを表しcandidateの挙動へ渡さない。paired compare_cellsはprofiles:[native]という分類だけで両artifactへ同じ2引数、両方current schema2を要求する。過去幅指定Rustbinaryを受理する互換分岐なし。probe trial/collector/cleanup/failed fragment保存と統計は維持し、testを現行readyへ更新する。通常試験と1pane emptyの実probe起動確認を行う。正式性能測定は本workではしない。

## 物理削除 / 資料
A4の幅専用3artifactを削除、xterm noticeはparameter側利用がある間保持。kernel幅hook変更のcurrent説明、native幅/測定consumer/未完了qu irkの範囲を更新する。旧hash/patchの包括整理は親T3の後続と明記し、幅削除で全kernelがupstreamへ戻ったと扱わない。

## 検証 / AC対応
- AC1: root全WidthProfile/hook/widthartifact consumer audit、all-target compiler、旧APIなし/aliasなしを確認。
- AC2: native_width/response_role、compactCell16byte、必要なfork標準幅試験、finite入力/応答/観測、Python probe validator/collectorの正常/不正/失敗証跡、clippy/fmt。旧queries/kernel/metadata oracleは当leaf受入に実行しない。
- AC3: release terminal/current Rust probe起動、aidev13既存入口+native terminalを14本目へ追加、外部committed14smoke、重要T1taskcheck/cross/fresh final/task別local commit。残る端末quirk/他OS/正式性能/製品統合は未完了。

## 構造評価
責務間の新規依存・IO・所有・並行制御はない。幅callbackとpublic選択の削除、既存probe入力/出力の直接更新なのでarchitectureは省略する。現在のfinite facadeをlive PTYへ接続する設計変更は行わない。
