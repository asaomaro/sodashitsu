# レビュー記録: 端末別リマインダー

## タスク点検ログ

- T1 R1: delegated、CHECK ok / FINDINGS 0。共有wire・サーバー・保存・認証・期限・実サーバー試験の差分を独立点検した。
- T1 初回のroot原因推定（後に否定）: 復元がInvalidStateになる原因をflat保存DTOと共有型のstrictの組合せと推定したが、修正後も失敗した。小さな同依存probeでは原型のroundtripが通り、16MiB指定が共通JSONの8MiB上限を超えることが真因と確定した。不要な専用deserializeは撤去し、現在形式を維持した。既存の復元テスト本文はbyte一致を確認した。[初回の実行結果](evidence/t1-server-v1.log) [conv:-]
- T1 実行検証でのroot指摘: 同一期日の6件を実APIで作ると、期日から2,207ms後に3件しか届かない。同周期の期限到達分を一回の保存にまとめる修正を適用した。[実測](evidence/t1-batch-reproduction-v1.log) [conv:-]
- T1 試験のroot指摘: 保存を保留して共有writerを保持した状態で、同writerを必要とするHTTP logoutの完了を待っていた。実AuthServiceのResetToken受付で同期的に失効を確認し、保存を解放してからreset完了を待つ試験に修正した。本体の認証方式は変更していない。[初回の実行結果](evidence/t1-server-v1.log) [conv:-]
- T1 R2: delegated、CHECK ok / FINDINGS 0。保存DTO・期限バッチの規則全体・試験の待ち合わせと実サーバー回帰の修正差分を独立点検した。R1/R2とも実行結果の確認はrootの責務。この時点の実行検証でも復元は失敗した。R2時点の推定を正しいという証拠にはしない。T1はまだ完了扱いにしない。

- T1 debug R1: まっさらなTerra mediumがJSON上限の不一致を指摘し、rootが直接コードと小さなrelease probeで確認した。8MiBの現行共通上限を採用し、全pendingの将来の到着を含むバイト枠を作成・復元時に確保する。実装contextを替えて修正した。上限2回のtaskcheckは再実行せず、変更した規則はroot実行・cross・最終レビューで確認する。[実probe](evidence/parse-probe-cargo-v1.log) [conv:-]
- T1 補助診断: 本体の状態処理と同期テストをそのまま取り出した小さなrelease診断では5件が通った。HTTP・所有者・実IOは含めず、正式なサーバー検証の代用にしない。同じ5件を正式実行時に二重計上しない。[診断結果](evidence/t1-model-probe-v3.log)

## 全体レビュー

全タスク完了後にcross、test、別コンテキストでの独立最終レビューを実施する。上のrootの実行指摘を独立taskcheckの発見数へ混ぜない。

- T1 最終root検証: protocol1/server8/既存関連23、通常release実API、復元と同一期日の固定成果物負対照が通過した。ソースfreeze・各binary・試験コードのhash/modeも一致。T1を完了扱いにし、T2/T3・cross・fresh finalを続ける。[実行記録](test-result.md)

- [must] T2 R1 delegated FINDINGS 1: 削除・確認済みの結果不明後、再取得しても未解決の保留が残り、本文の読取りと以後の変更が同じ窓で利用不能になる。対象の現在状態を成否と区別して表示し、変更を再送しない明示的な保留解除が必要。根拠: `crates/desktop-assistant/src/reminders.rs` の `reconciled/follow`、`linux/reminders_window.rs` の一覧無効化と `wait_change`。[conv:-]

- T2 root追加観測: v3実GTKで本文確認後、親窓をPID指定で有効化しても子のFOCUSED状態がない。製品の復帰処理を診断・修正中。[全状態の生出力](evidence/t2-final-gtk-v3.log)。rootはGTK3公式の [Widget.grab_focus](https://docs.gtk.org/gtk3/method.Widget.grab_focus.html) と [Window.set_focus](https://docs.gtk.org/gtk3/method.Window.set_focus.html) を直読し、対象がfocusableかつmapped/realizedであることと、窓内のフォーカス設定を確認した。Labelだけが真因とする断定はしていない。[conv:-]

- T2 root静的追加指摘: 未確定中のdelete-event抑止が認証失効時の閉鎖要求も拒否する可能性を、実装とGTK3公式 [Window.close](https://docs.gtk.org/gtk3/method.Window.close.html) の一次読解で確認した。実GTKの再現はまだ未実施。失効時に先に隠し、同じダイアログの抑止を解除して閉じる経路と、結果不明の本文表示中に失効する試験を追加中。失敗後の再試行でsignal handlerが積まれない所有も点検する。[conv:-]

- T2 R2: delegated、CHECK ok / FINDINGS 0。R1の明示解除・現在値の有無表示、専用結果、切断・失効とsignal回収、焦点復帰をソースで確認した。rootの実GTKではfull・unknown ACK/DELETE4条件・unknown本文からの失効・既存設定画面が通過。後からの試験補助のmap待ち/一回取得の補強はcrossと独立最終reviewで点検する。R1指摘は実操作で解消を確認した。[conv:-]

- T3 実行前のroot点検: 初稿の無制限Event/status channelは1件の保留という仕様を満たさないため、producer側の現在値・取消epoch・最新1件と件数の共有状態へ変更した。回収後に最新状態を読み直し、無処理時はCondvarで待つ。設定は非追従・非ブロッキングで開いて通常ファイルと8KiB上限を検査する。終了signalはworker/CLIの回収後まで保持する。これらはビルド前の静的是正であり、実行した負対照や実障害の検出数に含めない。[conv:-]
- T3 R1: delegated、CHECK ok / FINDINGS 0。音声の有界状態・現在世代・CLI所有と停止・profile・GTK終了・試験の差分をソースで点検した。rootのRust40件・全GUI/実PCM/停止の実行が通過した。後から追加したPID/環境キーの観測はテストだけの変更であり、crossと独立最終レビューへ引き継ぐ。[conv:-]

- cross R1: delegated、CHECK ok / FINDINGS 0。8MiBと将来のエスケープ予算から端末別GET、変更応答/再取得、認証とGTK、音声baseline/取消/所有までの横断不変条件を現行sourceで点検した。taskの既済指摘は重複計上していない。全3taskとcrossを根拠にcodingを承認し、正式test R1の外部worktree smokeも通過した。[conv:-]

## 独立最終レビュー R1

- 別の新規context `/root/reminders_fresh_final_terra`（Terra medium）、READ ONLY。CHECK ok / FINDINGS 0、must0/should0/nit0。要件・設計・構造・決定・task、AGENTSと2条項、base `0368d066` から `fac64e78` までの製品差分、全検証入口と正式証跡を点検した。既済のtask指摘を再計上していない。
- 8MiBの将来到着予算、単一所有者と通常認証、変更結果不明と再読込、GTKの非表示/明示解除、音声のbaseline/取消/子回収の境界に新しい実不具合を認めなかった。レビューcontextは実行検証を行っていない。物理FSの結果不明を誘発していないという証跡の制約は維持する。
- 差分が複数責務を横断するため、autonomousの判断でwalkthroughを作成する。利用者の承認を必要とする方針変更はない。
