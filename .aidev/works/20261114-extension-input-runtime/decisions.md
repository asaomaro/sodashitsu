# 決定記録

## D1: W2aの受信流量と標準エラーログを次の結合単位にする
- 背景: line/process/flow/requestの独立部品は着地したが実readへrateが未結線。
- 決定: byte/request/stderrの制限をprocessへ結線し、表示可能な有限ログを追加するfull/autonomous workを進める。
- 理由 / 代替案: 非改行floodもread時点で課金する必要があり、header後の制御では不足する。登録/承認等のhost全体は別に扱う。
- 影響: 基点76d1340。task別local commit、途中pushなし、履歴保持、完了後も停止せず次workへ。原典/live/state不変更。

## D2: 原典定数の確認
- 背景: requirements草稿のring500行は誤記。
- 決定: 原典extension.ts:72をrootが直読し200行へ訂正。
- 理由 / 代替案: 既存互換を優先する。
- 影響: design/oracle/testは200行を固定。

## D3: Node固有の未完UTF8保留を保持
- 背景: 初回oracle比較でED A0をstdが即置換、Nodeが保留していた。
- 決定: 原典StringDecoderの広告幅による末尾保留を実装し、完成列/EOFはlossy復号する。
- 理由 / 代替案: stdのvalid_up_toだけではログ出力の時点が変わる。
- 影響: designの復号方式を追記し、UTF16/carry/ringの上限は不変。再探索1件として計上する。

## D4: 起動確認の計時を開始handshakeへ固定
- 背景: crossでreadyのqueue待ち時間に依存する誤失敗が見つかった。
- 決定: consumerを800ms遅らせ、ready後にgoを送ってから6要求のburst5超過を確認。
- 理由 / 代替案: producerが計時前に全送信できないようにする。
- 影響: 旧fixだけをrevert/rebuildして実失敗、byte復元/rebuild後pass。実flood子のrate待機中stopも追加。

## D5: 検証済みsliceを受入し、登録/承認へ継続
- 背景: 全体68tests/隔離8smokesと最終独立review0件。
- 決定: このworkをlocal deliverし次の未完了host taskへ進む。
- 理由 / 代替案: 全体T4は未完了で、進捗を過大にしない。
- 影響: remoteなし/途中pushなし/履歴保持を維持。人間review未実施。

## D6: deliver規模の記録を訂正
- 背景: numstatの867行追加を967と転記していた。
- 決定: CLIでdeliverの最新値を867へ訂正。
- 理由 / 代替案: 実測値と台帳を一致させ、履歴は消さない。
- 影響: 製品コード不変更。
