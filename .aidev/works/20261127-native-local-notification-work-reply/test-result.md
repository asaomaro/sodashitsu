# 検証 · 受け取った通知の作業要約を見て、同じ担当に返信する

## T1 設定保存と共有

- オフラインのreleaseをビルドし、隔離したループバックで `scripts/smoke_agent_conversation.py target/release/soda target/release/sodactl --summary-vue` を実行した。実Chromiumの管理WSとDOMで保存・再表示、別接続の確定イベント、編集中の本文の保持、保存の無効化、再読込を確認した。従来のローカルと実OpenSSH接続先の要約、差分・再生成、コピー、中断と接続切替の検証も通過した。生出力 `.git/aidev-notification-fixtures/summary-browser.log`。
- 二つの物理WSと別々のログインで、初期値、確定イベント、古い改訂と不正effortの拒否、同じ設定の再保存での改訂維持を確認した。保存した側が応答を読まずに切断した後の再接続とプロセス再起動後も、同じ確定値と改訂を読み戻した。未認証の接続は401で拒否された。未知schemaでは起動時に `InvalidState` が返り、文書は書き換わらなかった。生出力 `.git/aidev-notification-fixtures/summary-settings-two-ws.log`。
- Webのビルドと型検査、対象の `web/tests/client.test.ts` 154件、GTKの通知受信テスト11件、独立点検の修正確認が通過した。GTK上で共有設定から通知要約を使う操作は後続タスクで検証する。
- Rustの対象3テストで、閉じた設定要求と明示改訂、生成設定の正規化、保存値の正規形と検証を確認した。生出力 `.git/aidev-notification-fixtures/summary-settings-unit.log`。

## T2 同じ通知の作業要約を共有する

- 調査用の出力を外したreleaseを、二つの独立したネットワーク・PID・stateの試験環境で検証した。通常のシェルの前面ジョブが実際にWaitingを報告した。二つの物理管理WSが同じ通知を要求し、両方を閉じて通常観測の期限を過ぎてから再接続しても、担当UUIDと通知UUIDが一致し、モデル起動は1回だった。
- 未設定時のモデル起動は0。実行時は実際の会話抜粋と出力の資料ID、根拠のない検証節のnull、会話要約の保存と再開台帳への書込み0、作業端末への入力0を確認した。同時の再生成は一つに合流し、設定改訂で保持中のモデルと子を回収し、設定の変更と対応済みで古い結果を拒んだ。生出力 `.git/aidev-notification-fixtures/work-summary-two-ws-release.log`。
- 通常の会話要約と別の二つの通知を同じサーバーで実行した。同時にはモデルが2件だけ起動し、3件目は待機と応答した。通常の会話要約を解放すると待機中の通知が開始し、3件すべて完了した。実PTY入力は0。生出力 `.git/aidev-notification-fixtures/work-summary-slots-release.log`。
- 通知抜粋の対象3件で末尾窓・完結行・記録なし・読取り中の置換を確認した。プロトコルの対象テストで欠落した節と未知の資料IDの拒否を確認した。サーバーのキュー点検で128件の満杯拒否と最も古い完了済み項目の退避を確認した。180秒の期限と画面の実結合は後述の追加検証で確認した。

## T3 VueとOSへの通知の一言

- 実Chromiumの対象テストで、配布Vueの実DOM、WebSocket、Notification APIを観測した。OSの条件成立から15秒で簡潔な通知が一度表示され、遅れて要約が届くと現行トーストと履歴の一言だけが更新された。OSの追加通知と履歴保存への一言の書込みは0。要約応答とその遅延は隔離fixtureで制御し、同一オリジンの配布Webアセットを差し替えた。生出力 `.git/aidev-notification-fixtures/t3-chromium.log`。サーバー・GTKを含む固定配布版の結合はT5で検証する。
- 実管理WebSocketで別々の会話の購読を保持し、一方だけを解除して他方の変更をそのIDで受け取った。既存のSSHアタッチ経路も通過した。単一購読へ戻した対照では解除結果の期待が失敗し、持続する購読集合へ復元後は同じ試験が通過した。生出力 `.git/aidev-notification-fixtures/t3-source-watch-{positive,ssh,negative,restored}.log`。
- 最終のWebビルド・型検査と対象Vitest 13件が通過。容量応答後の限定再試行、64件目の一言、OS配送の一回性と履歴への保存境界を確認した。

## T4 現行担当への明示返信

- 初期の統合release候補を隔離し、同じClaude前面ジョブの実PTYで、複数行のブラケットペースト本文と別の確定キーを実受信バイト列で照合した。元の物理接続を閉じた後、同じ認証済みセッションの新しい接続から同じ試行の `written` を取得した。別セッションと変更した試行IDからの照会、再送による追加入力を拒否した。生出力 `.git/aidev-notification-fixtures/reply-receipt-initial.log`。
- 同じ候補で、本文を受け取った直後に同じ担当が入力不可画面を描く実試験を行った。UTF-8本文と制御バイトを含む実書込み73バイト、確定キー0。元の接続を閉じ、同じセッションで `partial.bytes = 73` を取得した。最新候補での再確認は結合検証に残る。
- 通知専用の停止点で空欄の確認後に実書込みを止めたサーバーの回帰試験は、同じCodex担当・同じrunの画面を入力不可または入力可能な非空欄へ変えた場合に `Unwritten` と実PTYへの0バイト、画面を変えない対照で `Written` と実際の本文・確定キーを確認した。控えの対象テスト4件、既存PTYの分割書込み4件を確認した。コマンドと生出力 `.git/aidev-notification-fixtures/t4-server-focused-results.txt`。
- GTKのライブラリ対象19件と実行ファイルの `native-ui` 型検査が通過した。要約無効時も証明済みの担当へ手動返信できるようにし、部分結果の正当な最大8204バイトの扱いを確認した。実操作の追加検証とサーバー・配布Vueとの結合は継続中。
- T3の実結合で、端末表示の購読解除によるnullをrun停止と誤認して、背景ペインの要約を取り消す不具合を確認した。修正版の対象14件、旧条件を戻した負の対照の失敗と修正版への復元を確認した。最新の配布物を埋め込んだ同一サーバーへ実ChromiumとGTKを同時に接続し、同じ4 UUIDの通知を両方が要求し、実DOMとAT-SPIに同じ一言、モデル起動1回、実PTY入力0を確認した。生出力 `.git/aidev-notification-fixtures/joint-work-summary-hidden-fix.log`。
- 最新候補で完全・部分の両実PTYシナリオを再実行し、それぞれ同じ認証済みセッションの再接続で正確な控え、異なる資格と改変したIDの拒否、再送による追加0を確認した。生出力 `.git/aidev-notification-fixtures/reply-{receipt,partial}-hidden-fix.log`。
- 同じ通知を2本の同一セッションのWSから異なる試行IDで同時送信し、応答を読まずに両方を切断した。勝者の控えは再接続からpendingを経てwrittenとなり、敗者の控えは作られなかった。実PTYには勝者の本文と確定キー55バイトだけが届いた。改変試行の再送は追加0、別セッションの照会は拒否した。
- GTKのモデル無効時の手動返信を実XvfbとAT-SPIで確認した。詳細の見出しのFOCUSED=true、原文の開閉、物理Enter・KP Enterによる編集、明示送信前のPTYと返信要求0、送信後の正確な本文・確定キー1回と「端末に送信済み」を照合した。生出力 `.git/aidev-notification-fixtures/reply-focus-gtk.log`。
- 実GTKでモデルの返信案の遅着・再生成中に編集本文が保持され、置換確認の取消・確定と閉鎖時の破棄確認の取消・確定を操作した。現存する元の通知行へのフォーカス復帰と、全操作中の実PTY入力・送信要求0を確認した。生出力 `.git/aidev-notification-fixtures/reply-editing.log`。
- 最終部分応答を読まず元のWSを切断する試験で、同じセッションの再接続からpending、本文で通知行が退役した後のpartial 73バイトを取得し、Enter0・別資格と変更IDの拒否・再送0を確認した。生出力 `.git/aidev-notification-fixtures/reply-lost-partial.log`。
- 公式Codex 0.172.0の `--no-daemon` を隔離loopbackの応答先で実行し、同じCompletedと担当UUIDへの手動返信、pendingからwritten、実端末と応答先への本文1回、元通知の退役を確認した。生出力 `.git/aidev-notification-fixtures/official-codex-work-reply.log`。
- 新しい書込み前の出力確認だけを隔離worktreeで外した負の対照は、非空になった入力欄へ23バイトの本文・確定キーが届くことで失敗した。コードとテストを元のコミットに復元し、同じ専用ビルド先で3ケースが再び成功した。生出力 `.git/aidev-notification-fixtures/t5-first-write-{negative,restored}.log`。
- GTKで本文後の入力不可画面を作り、実PTYの本文19バイト・Enter0と「一部送信（端末への書込み 19 バイト）」を照合した。同じ画面からの追送は0。生出力 `.git/aidev-notification-fixtures/reply-gtk-partial.log`。
- GTKで返信応答と再接続後の状態応答を実中継で遮断し、「結果不明」、編集本文の保持、再送不可、元の端末の確認が失敗する表示を確認した。遮断解除後は元の6 UUIDの同じ試行で実サーバーのWrittenへ復旧した。実PTY本文・確定キーは1回。生出力 `.git/aidev-notification-fixtures/reply-gtk-unknown.log`。
- 最終の通常回帰でWeb全49ファイル684テスト成功。配布版を使うChromium通知の通常13件は12成功、隔離GTKを要求する既存1件は省略。今回の別の実Chromium・GTK合同試験は成功している。生出力 `.git/aidev-notification-fixtures/t5-web-vitest.log` と `t5-notifications-playwright.log`。

## 固定コミットの起動確認

製品コードの一致を確認したreleaseバイナリを使い、別のclean worktreeから実行した。c1be617dの4系統と、検証側の一時的なAT-SPI削除済み参照の再取得を加えたb983895dの5系統を合わせて9系統を確認した。両コミット間のcrates・web/dist・Cargoに差分はない。前半の試行はunknownの検証側エラーで中断しており、9本一括成功とは数えない。

```
$ scripts/aidev smoke 20261127-native-local-notification-work-reply
smoke: pass (exit 0, 5 本)
```

前半は実Chromium/GTK合同表示、GTK返信、編集・確認とフォーカス復帰、GTK部分送信。後半はGTK結果不明からの回復、実PTY完全・部分・応答喪失、同時送信、公式Codexからの返信、既存通知状態と再起動。ログは `.git/aidev-notification-fixtures/fixed-c1be617d-work-reply-retry.log` と `fixed-b983895d-work-reply.log`。一時的なaidev設定は元のバイトに復元した。


## 実時間の待機期限と最終受け入れ

6件を実際に受理し、最初の2モデルは120秒で期限、次の2件が起動、最後の2件は受理から181.0秒の照会でerrorとなり、起動件数は4のままだった。枠を解放して明示refreshするとreadyとなり、保持したモデルと子のプロセスidentityがすべて終了したことを確認した。生出力 `.git/aidev-notification-fixtures/queue-180-reconnect.log`。

AC1〜AC5とAC-I1〜AC-I5は、上記の実サーバー、実PTY、実Chromium、実GTK、固定コミット起動の組み合わせで合格した。適用範囲は認証済みローカル管理接続とLinuxの対象画面、公式Codexの完了は0.172.0の `--no-daemon`。通常TUIと遠隔の既存通知は前作業の固定証跡と通常ブラウザーのSSH回帰を維持した。既存ブラウザーsuiteのGTK1件は省略件数として記録し、今回の専用実GTK合同試験で対象機能を別途確認した。
