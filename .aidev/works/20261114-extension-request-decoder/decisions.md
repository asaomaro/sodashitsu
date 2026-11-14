# 決定記録
- D1: 基点de35766、全体W2aのheader/不正行制御だけを次sliceへ。W0/W1a準備の依存を満たしたが、残るhost全体の完成は宣言しない。
- D2: paramsはRawValueでsyntax検証し借用する。JS JSON.parse/stringifyの任意payload正規化（overflow→nullや重複キー等）は将来のforward/reply境界で扱い、今回APIで正規化済みと呼ばない。
- D3: raw_valueを使用するoptional JSON featureを追加し、UTF16 headerを小さな専用型で保持する。JS実行engineを導入せずNode拡張の実行方式を変えない。
- D4: task別local commit/途中pushなし/履歴保持/判断不要なら継続という利用者指示を維持する。
- D5: RawJson/UTF16の共有部品は全体architectureのJSON責務に従いprotocolへ置く。key一致はallocationしないUTF16 iteratorで判定し、header値だけ最大64unitsを所有する。T4はtest/review工程で消化。

- D6: 全体59tests/隔離7smokesと最終独立review指摘0でこのsliceを受入。親T4は未完了のまま。remote未設定と途中push禁止方針を維持し、次に受信pump/ログ/流量制御の結線へ進む。
