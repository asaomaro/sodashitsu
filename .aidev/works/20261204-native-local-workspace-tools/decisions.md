# 決定記録

## D1: 通常のローカルPJ作業を一つのfull/autonomous workにまとめる

- 背景: 全Rust移行の自律継続・利用者の操作単位での分割という既存指示と、固定台帳T9.04.workspaceの残件に基づく。前workの通常TUIファイル送信はf684ddc6でmain統合・push済み。
- 決定: 通常TUIと通常認証CLIでPJを設定し、ファイルを探す・読む・編集/保存・結果確認、Git読取りと端末復帰までを扱う。CLIの作業先作成/改名/終了も同じworkspace選択の入口として含める。full/autonomous、上流Sol medium、実装/検証/独立点検Terra medium。rootが一次source照合・実行・Git・state/metrics・チェックを所有する。
- 理由 / 代替案: サーバー/CLI/TUIやAPIごとのmicro workに分けない。一方、会話の作業先固定と、その後のメモ等への適用はworkspaceの明示選択とは独立した利用者ゴールであり、このworkへ混ぜない。SSH書込みや永続ビュー配置も独立範囲。変更が数十ファイルを大きく超える見積もりならdesign/tasksで利用者ゴールを再評価する。
- 影響: 固定T9.04.workspaceは本workだけで全残範囲を閉じたと見なさず、researchで他の残件を具体化し証跡が揃うまで重みを加算しない。既存のweights/ID/baselineを変えない。元repo・固定TS・稼働サービス・実state/資格へ変更しない。各task commit/push、独立最終/strict後のno-ff main統合後も次の利用単位へ続ける。

## D2: 結果の再発見と対象IDの出所を受入へ明示する

- 背景: requirements独立R1で初回保存応答喪失と画面閉鎖後の追跡、CLIの相対パス/文書IDのPJ出所、CLI終了確認の主体に3指摘があった。
- 決定: AC4へ保存送出前に得た文書IDの再発見と有効な元session/追跡期間の再照会、AC2/3へworkspace/PJから得たscope/文書IDの対応、AC1へCLI終了確認を明記する。TUIのAC-I2から新規CLI操作を除く。
- 理由 / 代替案: 追加の永続状態や新プロトコルを先に要求せず、現行の文書IDと認証境界で利用者が不明結果を確かめられる条件を定める。
- 影響: research/designは結果・draftの表示所有と送信権限を分け、既知のIDを隠さない。要件範囲は変えずR2で内部一貫性を再点検する。

## D3: 発行済み文書IDをCLIの保存先とし、終了Busyを無効果と決めない

- 背景: researchでReadReply/WriteStatusにworkspace/PJのechoがなく、既存保存IDがsessionとPJ epochに束縛されていることを確認。workspace終了はPOST/DELETEともstop要求後Busyの分岐がある。
- 決定: 一覧・検索・読込はworkspace→scopeを照合してその文書IDを出し、save/statusはその完全IDを唯一の対象にする方向をdesignで確定する。異なるworkspace/pathを添えて上書き先を変える入口や、未検証の組合せを「検証済み」と表示する実装は作らない。終了Busy/応答不明を処理なしとして自動再試行しない。
- 理由 / 代替案: 保存の直前に別の新規読込/新規ticketを作る案や、クライアントの編集可能なcontextを権限として扱う案は不要。既存サーバーのepoch・文書ID・結果照会を利用できる。終了は状態確認と新しい明示操作を分ける。
- 影響: requirementsの対象を変えず、AC2はworkspace付き一覧/検索/読込、AC3/4は読込由来のIDと結果照会に対応させる。scope/文書の由来を各CLIの出力で辿り、旧結果を現PJとして表示しない。

## D4: 通常workspace入口と原文を持つ有界editor、既存の保存契約を採用する

- 背景: researchは通常HTTP/実管理WS grantを使えること、TSのフォーム用部品が制御やTABを変換すること、既存modal中の切断では自動再接続が抑制されることを示した。
- 決定: 通常CLIはworkspace配下に通常認証用の操作をまとめ、担当用work経路は変更しない。TUIは未使用のprefix+wを候補に一つのPJ/ファイル画面を設ける。raw UTF-8本文とbyte境界cursor・表示projectionを分離し、元のCRLF/TABを保つ最小editorを用いる。既存ファイルDTO/保存broker/Git engineと現在のpause/描画ACK境界を再利用する。draftと一回の保存記録は有界に保持し、新規の送信権限と結果表示を分ける。
- 理由 / 代替案: 外部エディター/別JS基盤/一般IDEの追加、旧TS wireやフォームquirkの再現、新しいサーバーFS/Git実装は不要。PJ設定のcookie-only化や任意connection IDの生成ではなく、welcomeから検証した実IDを管理Socketへ保持する局所変更を使う。
- 影響: designでCLI構文・キー表・状態/所有と切断時の退避/報告を具体化する。未保存のkeyboard quitは確認へ通し、Signalとは分ける。保存結果の照会は元IDだけで行い、元runの存在しない復帰では入力を開放しない。50ファイル超の兆候はtasks前に見直す。

## D5: PJ操作・保存記録と編集の所有を別に照合する

- 背景: design独立R1で自己PJ変更と共通generation gate、遅いsavedによる新しい編集のdirty解除、dirty/待機中の記録導線、確認中の所有変化、CLI終端失敗の出力に5指摘を得た。
- 決定: 送出前のconfigは旧PJまで照合し、送出後のjournal保存は記録IDと世代へ束縛する。現PJ採用は同じ物理管理接続/workspace/runと最新の希望PJ一致で別に確認する。保存は送出時のdraft revision/hashと現在の全文・owner/docを一致させた時だけdirtyを解除する。未解決保存中は本文を凍結し、Ctrl+Rでdraftを保持して記録へ行き戻る。PJ/run等の失効で開いた確認と未確定のquit意図を退役し、旧draft/結果を表示用として保持する。
- 理由 / 代替案: 全ての返却を旧PJ generationへ一律に束縛すると自分の変更完了も拒否する。一方、記録の同一性だけで現在の編集を清算してはいけない。記録専用の導線を設け、破棄しないと照会できない画面にしない。
- 影響: CLI saveのsaved以外の終端はstderrに完全receiptとIDを含む失敗/不明として定義し、status観測の終了0と区別する。designを局所修正してR2で再点検し、architectureで型・所有を分ける。

## D6: 記録へ移るときの読取待機を取消し、安定画面へ戻す

- 背景: design R2で、Ctrl+Rが入力generationを進めた後に旧読取の待機画面へ戻ると完了できなくなるshould1を得た。R1の5指摘は解消済み。doccheckは2回の上限に達した。
- 決定: 一覧/検索/読込のHTTPと要求generationを取消しloadingを解除する。記録の戻り先は最後に描画済みの同ownerの安定した画面とし、自動再読込はしない。送出済みsave/PJ操作と結果IDはこの取消と別に所有する。
- 理由 / 代替案: 読取を自動再開するより、画面を戻して利用者の新しい明示操作に委ねる方が境界を単純に保てる。サーバーへ受理された保存を取消したと誤表示しない。
- 影響: rootの局所補足として記録し、doccheck R3は作らずarchitecture独立点検・実装taskcheck・cross・新しい最終レビューへ渡す。
