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
