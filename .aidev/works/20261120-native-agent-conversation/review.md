# 独立点検

- requirements R1 · 固定した入力の版と場所、過大・破損・追記のそれぞれの出力、通常ログインとSSHの失効、実処理枠の観測を明記した。
- requirements R2 · 指摘0件。
- design R1 · 有効なカーソル、末尾の状態ごとの `end` と `next`、固定エラー、既存実装の参照を追記した。
- design R2 · カーソルとFDの上限を2GiBに揃え、上限直前から読んで返した `end` の再利用と1バイト超過を試験する。
- architecture R1 · 図で通常WSとA/Bを分け、FDからは窓のデータを受け取り、読取り処理で応答を組み立てることを追記した。接続ごとの枠と共通枠、取消後の回収を分けて示した。
- architecture R2 · 指摘0件。
- tasks R1 · 模擬バイトのページ位置と実FDでのカーソルを分けた。生WSの固定エラー・本文の不在・回収後の再受付と、現在のBの対象を別のAや失効済みスコープで使う条件を明記した。
- tasks R2 · 指摘0件。

## タスク点検ログ

- T1 R1 [should] 過大行を飛ばした先が未完行だけでEOFを観測済みの場合は、通常経路と同じ位置・継続の扱いにする。 [conv:regression-negative-control]
- T1 R1 [should] 固定TypeScript版と同じ判定でメタの印を除外する。文字列のマーカーを持つレコードで再現した。 [conv:regression-negative-control]
- T1 R1 [nit] カーソルの省略と明示nullを区別し、nullを拒否する。 [conv:regression-negative-control]
- T1 R2 · 指摘0件。
- T2 R1 [should] メタデータで確認済みのパスがopen時に消えた場合は、同じ期限の再探索に回す。利用状況の候補スキップは維持する。 [conv:regression-negative-control]
- T2 R1 [should] 記録の置換と同じ記録内の不正位置を区別し、照合を改行検証より先に行う。 [conv:regression-negative-control]
- T2 R2 · 指摘0件。
- T3 R1 [should] 取消を実FDのopen後に止め、取消通知とは別に実処理を解放する。解放前の容量と停止待ちを実WSで観測した。 [conv:-]
- T3 R1 [should] HTTPの利用状況とWSの会話を一つずつ保留し、共通枠の超過と解放後の再受付を確認した。 [conv:-]
- T3 R2 · 指摘0件。
- T4 R1 [should] Bの本文を符号化した直後に物理接続だけ失効させ、A側の遮断と独立に、Bの同期送信が旧本文を受理しないことを観測する。 [conv:regression-negative-control]
- T4 R2 · 指摘0件。
- cross R1 [should] 同じrunにおける会話の切替が符号化後の同期受付でも旧本文を止めることを、run停止や記録読取り中の失効から独立に確認する。 [conv:regression-negative-control]
- cross R2 · 指摘0件。

## 最終の独立レビュー R1

- [should] Claude CodeとCodexの会話IDは同じ文字列を取り得る。旧エンジンの要求が報告切替後に到着する場合も、現在の報告の種類と会話IDの組を照合する。要求、設計、API手順を揃え、同じrun・同じIDのエンジン切替を実WSで確認する。 [conv:-]

## 最終の独立レビュー R2

AC1〜AC3を合格と判断した。修正候補 `2368dc4c` の会話WS9件、プロトコルと実OpenSSHの起動確認、種類の照合を外した実WS試験の失敗を確認した。未解決の指摘は must 0、should 0、nit 0。R1と合わせた指摘は should 1件。
