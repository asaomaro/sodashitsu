# タスク · VueでClaude Codeの通知の判断を共有する

ワイヤ型、認定Hub、Vue、配布の結合確認の順に進める。型、所有・公開、Vueの状態のT1〜T3を個別に独立点検し、T4は横断点検に含める。

- [x] T1 · 既存通知プロトコルに現在待機の購読を追加する。
      対象: `crates/protocol/src/notifications{.rs,/live.rs}` / 調査 R2
      依存: なし
      AC: AC1, AC3
      `notification_live_subscribe` に正規のworkspaceとwatch UUIDを要求する。初回応答と変更イベントはworkspace、同じwatch、正規の単調revisionと現行通知行だけ。通知行に既存のTargetとNoticeを使い、別workspace、重複ペイン・通知ID、nil、既存の最大ペイン数の64件を超えた出力を拒否する。要求のnil・非正規UUID・追加キーを各々拒否し、両出力で別workspace、nil、重複ペインと重複通知ID、零revisionを拒否する。単体で各拒否と規定のJSON、64件の許可・65件の拒否を確認する。Rust側のrevisionは整数からのみ両出力の正規文字列を生成する。受信側の非正規表記はT3で検査する。
- [x] T2 · 認定Hub、現在の機器と管理WSへ結線する。
      対象: `runtime/panes/{hub.rs,mod.rs,notifications.rs}`、`runtime/ws{.rs,/notifications.rs}` / 調査 R2
      依存: T1
      AC: AC1, AC2, AC3
      通知開始・実入力・run終了を既存Hubから配信し、反応できる速さに集約する。一つの現行watchと保留結果を所有し、選択変更・認証失効・切断を配信直前にも検査する。最初のAの結果をWSの送出候補に渡す手前で保留し、同じWSのBと二度目のAのwatch確立後に解放する。最初のAの結果を捨て、別WSは継続する。実入力を受けた同じrunの次の待機は通知IDだけが変わる。認証喪失と出力境界も通常WSで確認する。Bは既存の中継と現行経路を使う。
- [x] T3 · Vueの通知ベル、履歴と対象ペインへの導線を追加する。
      対象: `web/src/{client.ts,notifications.ts,components/WorkspaceSession.vue}` と通知表示部品、`runtime/ws.rs` の未対応OS応答 / 調査 R1、R2
      依存: T1, T2
      AC: AC1, AC2, AC3
      選択世代を渡し、現在待機と既存判断の初回値が揃ってから表示する。現在と同じ通知・runだけに判断を送る。新しいsnapshotの後に古い返信を返し、対応済みを戻さないことを単体で検証する。初回応答・変更イベントの両方でrevisionの `01`、符号と上限超過を拒否する。二つの初回値の到着順を入れ替え、どちらかだけの間の判断送信は0件。切替・切断で前の表示と保留を解除し、旧watchの結果を無視する。新接続を作った後にも旧操作の送信は0件。画面は既存選択でペインを開き、対象変更・切断時を表示する。
- [ ] T4 · 配布Vueで二画面、切替、再起動を確認する。
      対象: `web/tests` の実ブラウザー試験と `scripts/smoke` / 調査 R3
      依存: T2, T3
      AC: AC1, AC2, AC3
      実PTYに同じセッションのSessionStartとidle_promptを報告する。二画面のDOM、通知IDと判断フレーム、先送りからペインへの選択を照合する。遅延先送り、対応済みの再接続、状態ディレクトリ再利用の再起動、同じrunの新通知、ワークスペース・実OpenSSHでの機器切替、切断と新しいWSの復旧を確認する。再起動後、同じ元通知IDの対応済みがブラウザーの新しい実WSに届く。機器切替では切替先の購読とDOMを観測してから旧返信を解放する。認証喪失とrun交代の失敗表示を別々に確認する。外部の固定worktreeで `./scripts/smoke --notification-vue` を実行する。
