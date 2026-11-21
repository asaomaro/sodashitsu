# 独立点検

- requirements R1 [should] 「許可した」は利用者個別の承認と読めた。固定版に合わせ、利用者の開始要求で条件を満たすメモを含めると明記した。 [conv:-]
- requirements R1 [should] 固定リビジョンと元の試験パス、除外する既存引継ぎメモ名を記した。 [conv:-]
- requirements R1 [should] 書き出しの拒否、警告での続行、32MiB境界、空の完了片と範囲外を分けた。 [conv:-]
- requirements R1 [should] 5件目の拒否と物理回収後の再試行、SSHの旧WS無応答と選び直し後の旧ID拒否をそれぞれ記した。 [conv:-]
- requirements R2 · 指摘0件。
- design R1 [should] 開始応答の同期受付失敗と受付後のフラッシュ失敗の索引回収を定義した。 [conv:-]
- design R1 [should] 受信から開始10秒・片4秒を使い、転送期限・接続・報告変更と応答を分けた。 [conv:-]
- design R1 [should] Claudeの型は固定版の証拠条件を記載し、Codexの後続session_metaの別IDを拒否する試験を追加した。 [conv:-]
- design R1 [should] 予約名、大小文字の重複順、メタデータ名の完全一致を定義した。 [conv:-]
- design R2 [should] 片の4秒と転送の5分有効期限を別の応答にして、5分切れを優先した。実I/O中も別々の試験で観測する。 [conv:-]
- architecture R1 [should] 開始と片の通常応答、BからAの選択を通る復路を図示した。 [conv:-]
- architecture R1 [should] 全体枠の新規取得は開始だけで、全体4件を使用していても既存転送の片を取得できると記した。 [conv:-]
- architecture R1 [should] 索引の巻き戻しと撤去の所有参照を、ゲート外で実I/O→FD→枠の順に回収する。 [conv:-]
- architecture R2 · 指摘0件。
- tasks R1 [should] Claudeの非文字識別とCodexの後続session_metaの識別条件を実例にした。 [conv:-]
- tasks R1 [should] 開始10秒、全体4枠の消費中の既存チャンク、枠の回収後の再試行を記した。 [conv:-]
- tasks R1 [should] 開始受付失敗の巻き戻し、フラッシュ失敗の全転送回収、チャンク送信直前の失効を別々に観測する。 [conv:-]
- tasks R2 · 指摘0件。

## タスク点検ログ

- T1 R1 [should] 64KiBの標準base64と終端空片を実JSONの返却型で検証できるようにした。 [conv:-]
- T1 R1 [should] 作業メモの既存安全名に加え、固定版の転送で予約される COM0、LPT0 も拒否する。 [conv:-]
- T1 R2 · 指摘0件。
- T2 R1 [should] 固定版の最後の空白を検証時にだけ除き、原文とSHA-256を維持した。後続の完結行がある場合とU+0085を拒否する。 [conv:regression-negative-control]
- T2 R1 [should] 64KiBの境界を横切るUTF-8文字の完結行と、次の窓まで続く未完行を実ファイルで観測した。 [conv:-]
- T2 R2 · 指摘0件。
- T3 R1 [should] 私有状態ルートのFDから匿名ファイルを開き、名前付きの代替を作らない。書込前のFDが無名で所有者に限られることを検査する。 [conv:-]
- T3 R1 [should] BのWSリースと別に物理アタッチの終了を監視する。実WSを保ち、アタッチだけを閉じたあとに待機分を撤去し、実I/Oは取消と物理回収の後に枠を解放する。 [conv:-]
- T3 R2 · 指摘0件。
- T4 R1 [must] 送信待ちの保護対象フレームを失効後のCloseが書き出した。送信が失敗した経路は当該所有転送を撤去し、追加書込みをしない。実Bの保留フレームとリース限定の失効で観測した。 [conv:regression-negative-control]
- T4 R2 · 指摘0件。開始メタデータと片の双方で、物理Peerとセッションの生存中にWSリースだけを失効させ、キュー済みの応答が届かないことを確認した。
- cross R1 [should] 選択中Bの実OpenSSHの試験にもCodexの実報告・記録とチャンク復元を追加し、独立SHA-256、末尾行とグローバルメモの除外を確認した。 [conv:-]
- cross R2 · 指摘0件。

## 最終独立レビュー

- [should] R1 · Codexの候補選択は共通の先頭64KiBの検査を通ってから32MiBを確認していた。専用上限を候補の実FDを開いた直後、先頭の読取り前に適用する。表示と利用状況の既存上限も照合する。 [conv:regression-negative-control]
- [should] R1 · 要求の4秒・10秒で取消した後も実I/Oの完了を待ってから応答していた。期限の返信とWS処理中枠を早く返し、実処理の所有者が実FDと全体枠を回収まで保持する。 [conv:regression-negative-control]
- R2 · 残指摘0件。先頭を読む前の実サイズ上限、期限の応答と物理FD・容量の独立、二つの負対照、配布版の利用状況40件・実転送14件・実OpenSSHを独立再確認した。
