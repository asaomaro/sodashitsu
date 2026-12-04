# 内部点検

requirements R1 Sol: must1/should1。コマンド間同一性とidleの意味が曖昧だったため、各read/wait開始を同一性の起点、idleを現在の入力待ち観測と明記。特定ジョブの完了保証はしない。追加機能なし。

design R1 Terra: must1/should1。列挙の基準は最初のprojectionで原子snapshotは保証しないこと、候補観測で検出した変更は失敗にすることを明記。run変更は対象解決後から適用し、初回404/409/NotRunningも含める。

requirements R2 Sol、design R2 Terra、tasks R1 Terraは各0件。tasks start直後・委譲前にrootが試験範囲をsodactl全体から変更箇所に限定し規約リンクを直したため、reportにbytes変更noteが出た。点検者は修正後の本文を読んでおり、点検結果受領後の隠れた修正ではない。
