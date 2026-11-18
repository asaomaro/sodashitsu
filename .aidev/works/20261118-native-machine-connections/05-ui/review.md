# レビュー: 接続先のVue画面

## 文書点検ログ

### tasks R1
CHECK: findings
FINDINGS: 2
- [should] 接続先の切替をキーボードで実行・取消する検証とAC-I3をT3に置く。 — 根拠: tasks.md:17 [conv:-]
- [should] 保留結果台帳の満杯時と切替後に届いた旧応答を入力とする検証をT3に加える。 — 根拠: tasks.md:21 [conv:-]

### tasks R2
CHECK: ok
FINDINGS: 0
切替のキーボード操作、台帳の満杯と期限、旧応答の影響を検証する項目を確認した。

## タスク点検ログ

### T1 R1
CHECK: findings
FINDINGS: 3
- [must] エスケープ後の8 KiB上限を検査しないため受付前の拒否を不明として扱う。送信前bytesと正規413を確認する。 — 根拠: web/src/machine-client.ts:133 [conv:-]
- [must] 一覧のラベル・UUID衝突とSSH宛先の条件がRustと合わない。 — 根拠: web/src/machine-model.ts:86、web/src/machine-model.ts:120 [conv:-]
- [should] 照会・取消でも、受付時に確定したmachine IDを応答と照合する。 — 根拠: web/src/machine-client.ts:108 [conv:-]

### T1 R2
CHECK: ok
FINDINGS: 0
JSONエスケープ後の上限・確定413、一覧/SSHの登録条件、既知の接続先照合を再点検した。

### T2 R1
CHECK: findings
FINDINGS: 4
- [must] B2の復旧処理中にB3の通知が届くと、その最新接続の復旧が失われる。 — 根拠: web/src/App.vue:69, web/src/App.vue:129 [conv:-]
- [must] body読取の完了後に旧接続の応答を採用できる。 — 根拠: web/src/machine-scope.ts:104, web/src/client.ts:152, web/src/components/WorkspaceSession.vue:313 [conv:-]
- [must] 初回の監視購読が失敗すると、選択済みの接続先を停止せず、復旧も進めない。 — 根拠: web/src/client.ts:228, web/src/App.vue:84 [conv:-]
- [should] 接続先のアプリに、使えないローカルの表示・閉じる操作を提示する。 — 根拠: web/src/components/PaneView.vue:46, web/src/components/WorkspaceSession.vue:408 [conv:-]

### T2 R2
CHECK: findings
FINDINGS: 1
- [should] 監視購読が不正なACKを返すとscopeは停止するが自動再接続しない。 — 根拠: web/src/client.ts:214, web/src/client.ts:251 [conv:-]
根本の送信/表示、最新接続の併合、bodyの照合、確定した購読失敗の扱いは再点検済み。不正ACKも監視専用の既存の有界再接続へ入れた。R2上限のためcross・最終独立レビューで修正差分を確認する。

### T3 R1
CHECK: findings
FINDINGS: 6
- [must] 確認中に同じ接続先UUIDへ新しいpeer/profileが付いても古い同意を再利用する。 — 根拠: web/src/App.vue:18、web/src/App.vue:375 [conv:-]
- [must] 普段のサイドバーとモバイルの一覧がドラフト確認と台帳の記録を迂回する。 — 根拠: web/src/components/WorkspaceSession.vue:469、web/src/components/WorkspaceSession.vue:472 [conv:-]
- [must] 切替中に元scopeが失効し、宛先openも失敗すると元の入力権限を再照合しない。 — 根拠: web/src/App.vue:99、web/src/App.vue:278 [conv:-]
- [must] 終結済みの結果不明を示す表示receiptの操作IDを落とす。 — 根拠: web/src/components/WorkspaceSession.vue:414、web/src/displays.ts:149 [conv:-]
- [should] 旧表示ownerが実送信・照会の終結まで保持されない。 — 根拠: web/src/display-client.ts:270、web/src/display-operations.ts:51 [conv:-]
- [should] 開いているダイアログと台帳に15分を過ぎたIDが残る。 — 根拠: web/src/machine-leave.ts:51、web/src/App.vue:337 [conv:-]

### T3 R2
CHECK: findings
FINDINGS: 2
- [must] 32件の表示操作が保持上限に達すると、結果不明のreceiptを追跡中でも追い出せる。 — 根拠: web/src/display-operations.ts:37、web/src/display-operations.ts:49 [conv:-]
- [should] 選んだペインのズーム解除が失敗すると、旧ワークスペースに残るのに確定前にドラフトが消える。 — 根拠: web/src/App.vue:436、web/src/components/WorkspaceSession.vue:449 [conv:-]
R2上限後、表示・アプリ操作の追跡中のIDを上限到達時も保持し、実際に切替が成立してからドラフトを削除するよう修正した。crossと最終独立レビューに修正差分を渡す。

### T4 R1
CHECK: findings
FINDINGS: 3
- [must] 202は受付だけを返すため、状態確認まで「このPCへ戻る」が進まない。管理画面を閉じると復帰の選択が消える。 — 根拠: web/src/App.vue:380、web/src/App.vue:509 [conv:-]
- [should] 別の変更を行うまで期限切れの記録が残り、照会・取消を送れる。 — 根拠: web/src/machine-operations.ts:41、web/src/machine-operations.ts:80 [conv:-]
- [should] 明示した復帰の閉開経路と、revisionが変わった確認の送信拒否を実ブラウザーで観測する。 — 根拠: web/tests/machine-workspace.spec.ts:229 [conv:-]

### T4 R2
CHECK: findings
FINDINGS: 3
- [must] 復帰を選んだ場合の自動照会は、親設計の管理操作の規約に反する。 — 根拠: web/src/App.vue:439、親design.md:39 [conv:-]
- [must] 遅い完了応答で別の管理フォームの編集中にもダイアログを閉じ、入力とフォーカスを失わせる。 — 根拠: web/src/App.vue:431、web/src/components/MachineManager.vue:174 [conv:-]
- [should] 照会が期限後に応答した際に一時的に結果を公開し、別に作った期限で復帰を判定する。 — 根拠: web/src/machine-operations.ts:109、web/src/App.vue:403 [conv:-]
「状態確認で完了を確認したらこのPCへ戻る」と明示し、画面の閉開を越えて同じID・元scopeの選択を保持する。手動照会の成功だけを使い、別の編集中の管理フォームを閉じない。記録を所有する単一の期限で遅い応答を棄却する。R2上限後の差分はcross・最終独立レビューへ渡す。

### T5 R1
CHECK: findings
FINDINGS: 4
- [must] Bの有効期限をブラウザーの壁時計と比較し、時計差で有効な担当情報・規約一覧を拒否する。 — 根拠: web/src/agent-client.ts:93、web/src/work-client.ts:94 [conv:-]
- [must] B再起動後の新peerの正常なHelloを、旧peerの期待値で試験の中継が拒否する。 — 根拠: scripts/machine_web_fixture.py:113、scripts/smoke_machine_ssh.py:476 [conv:-]
- [should] 拡張に依存するタブ・ペインの閉鎖を、確認段階まで利用者に提示している。 — 根拠: web/src/components/WorkspaceSession.vue:329、web/src/components/WorkspaceSession.vue:497 [conv:-]
- [should] capabilityが提供されない接続先で観測ownerを生成している。 — 根拠: web/src/components/WorkspaceSession.vue:138、web/src/components/WorkspaceSession.vue:147 [conv:-]

### T5 R2
CHECK: findings
FINDINGS: 1
- [should] 保護されたリモートタブの閉じる操作を無効にした理由が画面に出ず、削除の案内も現画面での作業を促す。 — 根拠: web/src/components/WorkspaceSession.vue:502、web/src/components/WorkspaceSession.vue:505 [conv:-]
接続先の操舵室で行う案内を追加し、保護タブと通常の端末タブの実ブラウザー検証を追加。R2上限後の修正はcrossと最終独立レビューへ渡す。

### cross R1
CHECK: findings
FINDINGS: 3
- [must] ペインの初回表示待ちが切断で解除されても、選択済みUUIDを使ってドラフトを破棄できる。 — 根拠: web/src/components/WorkspaceSession.vue:228、web/src/client.ts:428 [conv:-]
- [must] 別の管理操作を確定すると全体watcherが旧成功を再評価し、旧操作を再照会していなくても画面を閉じる。 — 根拠: web/src/App.vue:396、web/src/App.vue:531 [conv:-]
- [should] 恒久smokeに存在しないVitestファイル名が入り、T1の試験を取りこぼす。 — 根拠: scripts/smoke:17、web/tests/machine.test.ts:1 [conv:-]

### cross R2
CHECK: findings
FINDINGS: 1
- [must] 切替失敗時にドラフトを保つが、仮の宛先選択が残り、元のファイル編集を違うプロジェクトの文脈で表示する。 — 根拠: web/src/components/WorkspaceSession.vue:229、web/src/components/WorkspaceSession.vue:468 [conv:-]
新しい選択を上書きしない範囲で、失敗した切替の前のペインを復元する。実ブラウザーで切断後の元ペイン・プロジェクト・ドラフトを確かめ、R2限定差分を新規コンテキストの最終レビューに渡す。

## 独立最終 R1
CHECK: findings
FINDINGS: 5
- [must] B scopeが切れてからWebSocket closeが届くまで、ハッシュ確認中だった旧規約本文を採用できる。 — 根拠: web/src/work-client.ts:129、web/src/App.vue:89、web/src/machine-scope.ts:105 [conv:-]
- [must] 編集破棄・結果保留の最終確認で、選んだ接続先とワークスペース名が消える。 — 根拠: web/src/components/MachinePicker.vue:102、web/src/components/MachinePicker.vue:123 [conv:-]
- [should] このPCの一覧購読が一時拒否されても通常Clientは同じダイアログ中に回復しない。 — 根拠: web/src/client.ts:262、web/src/components/MachineManager.vue:198 [conv:-]
- [should] 終結済みの結果不明操作で表示・アプリの記録枠が埋まると、利用者が追跡を終了できず次の操作を開始できない。 — 根拠: web/src/app-operations.ts:55、web/src/display-operations.ts:34、web/src/display-operations.ts:52 [conv:-]
- [should] 別peerになり旧IDのワークスペースが消えた場合、現在の選択を戻す欄が隠れると同じ接続先を選び直せない。 — 根拠: web/src/App.vue:74、web/src/App.vue:366、web/src/components/MachinePicker.vue:112 [conv:-]

## 独立最終 R2
CHECK: findings
FINDINGS: 1
- [should] 最後に受付済み・処理中だった結果は、サーバー側の記録を失って `not_found` で照会を終了しても古い状態が残り、追跡を終了できない。 — 根拠: web/src/app-operations.ts:29、web/src/app-operations.ts:124、web/src/display-operations.ts:49、web/src/display-operations.ts:126 [conv:-]

## 独立最終 R3
CHECK: ok
FINDINGS: 0

`173d74b..148c276` の限定差分を独立コンテキストで再レビューした。確定した結果の保持、受付済みで失効した記録の追跡終了、照会中の終了禁止と同じ ID での明示操作、ブラウザーの不正フレーム注入の同期と R4 の証跡を確認した。

## 独立最終 R4
CHECK: ok
FINDINGS: 0

`5bf044b..a2fb7b4` の限定再レビューは指摘なし。その後、親横断R2で他の4xxにステータスだけの分類が残ることを確認した。

### 親横断 R2 からの差し戻し
- [must] リモート変更のエラーは、ステータス・JSON media・正規本文が揃った場合にのみ既知の拒否にする。 — 根拠: web/src/client.ts:198, web/src/client.ts:225 [conv:-]

## 独立最終 R5
CHECK: ok
FINDINGS: 0

`a2fb7b4..1167b4e` の限定差分で、正規のA/Bエラーだけを確定とし、不一致JSON・非JSONを結果不明にする修正を確認した。通常のBの409、認証と読み取り、ローカルの経路、実ブラウザーと負対照を照合した。

## 独立最終 R6
CHECK: findings
FINDINGS: 2

- [must] 成功応答の通常JSONパースが重複キーを上書きし、矛盾する削除結果を成功にできる。 — 根拠: web/src/client.ts:240, web/src/client.ts:873, web/src/client.ts:888 [conv:-]
- [should] 停止の成功応答が終了報告の型だけを検証し、リーダーや入出力を回収していない状態でも成功と表示する。 — 根拠: web/src/client.ts:906, web/src/protocol.ts:144, crates/server/src/runtime/panes/snapshot.rs:76 [conv:-]

## 独立最終 R7
CHECK: ok
FINDINGS: 0

`94cb695..be64163` の限定差分を確認。スコープ付き変更の重複キー拒否、停止終了の四条件、ローカル経路、実 B の停止と再起動、変更前の2件の失敗を照合した。
