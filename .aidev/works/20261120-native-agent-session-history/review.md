# 独立点検

- requirements R1 [should] 検索の対象欄、TypeScriptの固定入力、既定件数と最大件数を明記した。 [conv:-]
- requirements R1 [should] 一覧を再取得する期限、上限、FDを開く前の置換とその観測を明記した。 [conv:-]
- requirements R1 [should] 起動の拒否・取消・失敗と応答喪失を分け、実ペインと作業先で照合する。 [conv:-]
- requirements R1 [should] A/Bの見出し・作業先、実B識別子の別スコープからの拒否と、その間の公開・起動確定の時点を明記した。 [conv:-]
- requirements R2 [nit] 一覧と起動の失効を別々の試験にする。 [conv:-]
- design R1 [must] 構造保存と起動許可の確定を別時点にし、同期受付と実spawn、保存済みペインの停止を明記した。 [conv:-]
- design R1 [should] 応答喪失後は構造とrunから確認し、同じ引数の再送は別操作であることを明記した。 [conv:-]
- design R1 [should] セッションの全体300件、キャッシュの並行処理、接続と各共有枠、期限を明記した。 [conv:-]
- design R1 [should] 認証と物理接続の失効、期限、容量の各結果と参照先を明記した。 [conv:-]
- design R2 · 指摘0件。
- architecture R1 [should] 通常ログインとBのTerminalClientの往路、Bの同期受付とAの下流送信を図に置いた。 [conv:-]
- architecture R1 [should] 構造保存、実記録・PJの再確認、同期確定、実PTYと取り消し後の状態を図示した。 [conv:-]
- architecture R1 [should] WSごとの保留と、一覧・起動の全体枠や期限、実処理を回収する時点を記載した。 [conv:-]
- architecture R2 · 指摘0件。
- tasks R1 [should] 一覧・再開の接続共通枠、担当起動との枠の共有と実回収をT4で観測する。 [conv:-]
- tasks R1 [should] 構造保存後・起動確定前の二種類の差し替えで実runと元ペインを観測する。 [conv:-]
- tasks R1 [should] Bの送信・起動確定とAの復路を別々に止め、古いスコープを再利用する。 [conv:-]
- tasks R2 · 指摘0件。

## タスク点検ログ

- T1 R1 [should] 同じ検証済みの会話ID型を一覧の行と再開の入力に使い、フラグと同じ形の識別子を作れないようにした。 [conv:regression-negative-control]
- T1 R2 · 指摘0件。
- T2 R1 [should] 同じCodex会話の候補が複数ある場合に、一覧と再開で候補の更新順と先頭IDの照合を共有した。 [conv:regression-negative-control]
- T2 R1 [should] メタデータの確認後に消えた会話を一覧から外し、他の行を返しつつ partial を立てる。 [conv:regression-negative-control]
- T2 R1 [should] Codexの日付階層は次の子ディレクトリーを開く時点にも探索の期限を確認する。 [conv:regression-negative-control]
- T2 R2 [should] 上限内で探索した候補を一覧・再開で揃えてから、再開対象の種類とIDを絞る。上限外に新しい重複を置いた実ファイルで照合した。 [conv:regression-negative-control]
- T3 R1 [should] WebSocketが書込める状態になった後、同期受付直前にログアウトさせる。受付時の権限確認そのものを試験した。 [conv:regression-negative-control]
- T3 R2 · 指摘0件。
- T4 R1 [must] WSの受信側を閉じた時点で起動許可を失効させる。接続リースが閉鎖フレームの送信まで残る間も、未確定の再開は実PTYを起動しない。 [conv:regression-negative-control]
- T4 R1 [should] 元ペインの実出力を観測し、既知の入力でエコーが見えた後、再開の成功と保存後の拒否で元ペインへの追加出力がないことを照合した。 [conv:-]
- T4 R2 · 指摘0件。
- T5 R1 [should] 実OpenSSH試験で、履歴のcwd、元ペインのcwd、現在設定したPJをA・Bで分け、一覧と新しい実PTYの作業先を照合した。 [conv:-]
- T5 R2 · 指摘0件。実OpenSSHでA/Bそれぞれの3種類の作業先、設定の保存結果、起動した実PTYのargv、旧スコープの拒否を再確認した。
- cross R1 [must] 保存後の二回目の記録確認から起動までの待ち時間にも同名の差し替えを拒否する。実PTY所有経路に記録の名前・ディレクトリー・完全なメタデータの再検査を追加した。 [conv:regression-negative-control]
- cross R1 [should] 固定TypeScript版の再開も保存されたpane.cwdを使う。PJ未設定時の基準はペインの起動cwdと明記した。 [conv:-]
- cross R1 [should] 隔離実OpenSSHでもBの起動確定待ちの間に物理接続を閉じる。全起動枠を回収してから、再選択したBで停止した追加ペイン、元run、受領書一件を照合する治具を追加した。 [conv:-]
- cross R2 [should] PTYや監視FDの準備の後、Command::spawn直前の既存フックに記録の照合を移した。準備済みのフックで止めて記録を差し替え、エンジンの起動を拒否する。最終独立レビューでも差分を確認する。 [conv:regression-negative-control]

## 最終独立レビュー

- [should] R1 · 配布版の実WSで、8192個の空白の後に「動画を作る」とある最初の発言が、見出し「 」になって検索できなかった。固定TypeScriptの `recordMessage` でも本文8192 UTF-16単位を先に適用する。共有の発話抽出を使い続け、履歴では最大128KiBの入力から空白を畳んでから150単位で区切る。本文ページには従来の8192単位を使う。 [conv:regression-negative-control]
- R2 · 残指摘0件。共有の発話抽出と履歴の空白処理、現行ページの8192 UTF-16単位と部分表示、実ファイルによる負対照と修正コミットの別作業ツリーの結果を独立再確認した。
