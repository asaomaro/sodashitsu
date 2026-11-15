# 要件: 現在の拡張登録を安全に更新するAPI

## 背景 / 課題
親native-sodashitsu T7ではRust/Node拡張の起動、状態/ログ、画面からの有効/無効とproject承認判断まで接続済み。新しい利用者が登録を追加・編集・削除するには、まだ設定ファイルを直接書く必要がある。設定編集の保存先・他登録・手動編集との競合・承認/現在run・応答喪失を曖昧にしたままUIだけを作ることはできない。

## 目的 / ゴール
認可された画面用clientが、現在のuser/project登録を取得し、確認した内容に対する追加・更新・削除を有界なAPIで保存できる状態。競合や不正な現在ファイルを上書きせず、受理した保存の結果を通信断後にも区別できる。Vue編集UIを次leafで接続するため、今回は保存・controller・HTTPの境界までを扱う。

## ユーザーストーリー
- US1: 画面の開発者として、登録の現内容と競合検査に必要な情報を取得したい。利用者に確認してもらった対象だけを変更するため。（AC1, AC2, AC3）
- US2: 新規利用者として、Rust製native/Node.js製JavaScriptの登録を追加・更新・削除したい。他の登録や承認判断を意図せず変更しないため。（AC2, AC4, AC5）
- US3: 利用者として、切断・競合・保存失敗でも保存の実結果を確認したい。二重更新や不正なファイルの修復上書きを避けるため。（AC3, AC6, AC7）

## スコープ
### 対象
- 現在のuser登録と、既知workspaceに属するproject登録の明示読取。
- 現在形式のEntryの追加・更新・削除と、その登録文書への有界な保存。
- 実画面の同session grant、対象範囲、競合検査、accepted IO/run/権限/結果の所有と認証HTTP。
- 正常なサーバ再起動、実Rust/Node peer、現在の管理UI/APIを退行させない検証と利用者/API文書。

### 対象外
- Vueの登録編集フォームは次leafへ分ける。本leafはUIを変更せず、既存のstrict current応答を壊さない。
- package pack/install/remove、SDK整備、業務service routing、残サービス/desktop/media/正式性能/他OSは後続。
- Node版の初回引継ぎ、旧形式/別名/互換reader、本体に組み込むconverter。
- 任意pathへの一般ファイル編集、OS sandbox、利用者が保存後に行う無協調な手動編集の永久的な凍結。

## 機能要件
- userか既知workspaceのprojectを選び、実際の適用範囲・保存先・現在文書・存在/診断と競合確認情報を取得できる。bodyの任意root/pathを保存先として信用しない。
- 空の新規登録は現在形式の通常の初期作成として扱う。既存の不正/未知version/読込不能/不適切な対象を推測して救済・置換しない。
- 単一登録の追加・更新・削除で、同文書の他Entryを保持する。Rust/Nodeの実行先・args・cwd・allow・view等は既存current modelの検証と上限を通す。宣言だけでプロセスを実行しない。
- 確認後の手動変更や重複ID/古い対象を検出し、他の変更を黙って上書きしない。現在文書の削除/置換やsymlinkへの付け替えも安全に扱う。
- projectの登録変更を自動承認しない。有効設定と承認を分け、digest変更と削除に伴う対象run/権限を整合させる。他の登録・root・runへ影響を広げない。
- 変更は実native画面接続と同sessionの権限を必要とし、dequeue/effect ownerでも失効を確認する。NDJSON拡張へ管理権限を渡さない。
- callerの切断後も受理した保存/失効/回収を所有し、現在の結果照会と同じ方針で確定/拒否/取消/結果不明・保存effect/cleanupを区別する。変更を自動再送しない。

## 非機能要件 / 制約
full/autonomous aidev、各重要taskの独立taskcheck・全体cross・fresh final・修正の負対照と再review。各task local commit、途中pushなし。保存サイズ/件数/worker/queue/結果保持は有界。accepted IO実完了までleaseを保持する。元repo/固定参照/稼働server/実state/実資格情報は不変更。正式な軽量化性能を本leafで測定済みとしない。

前leafが約33filesへ増えた反省から、今回のbackendは約20product files以内を目安にresearch/tasksで具体的に見積もる。責務や所有の境界が増える場合は実装前に保存coreとHTTPを別leafへ分け、Vueフォームを同時に足さない。

## 完了条件 (受け入れ基準)
- [x] AC1: 隔離したuser/projectの現在文書とmissing初期状態を明示読取でき、取得した範囲/保存先/競合情報を確認できる。読取だけで設定保存・起動/再起動を起こさない。
- [x] AC2: 現在形式のnative Rust/JavaScript Node登録を追加・更新・削除でき、他Entryを保持し、通常再起動後も保存内容を利用できる。
- [x] AC3: 古い競合情報、重複ID、消えた対象、手動変更を入力に、他変更を上書きしないことを確認できる。不正/未知version/読込不能/symlink等を修復上書きしない。
- [x] AC4: projectの未承認・digest変更・削除と、対象run/権限の失効・回収が整合し、他root/登録/runを変更しない。保存失敗/不明時の状態も診断できる。
- [x] AC5: execution/args/cwd/allow/views/Unicodeと文書合計のcurrent検証・件数/byte上限を通し、scope違反や不正JSONを保存しない。
- [x] AC6: 未認証/失効・別session/偽/閉じた画面・不正Host/Origin/target/bodyを拒否する。bodyが任意の保存path/rootやNDJSONの画面権限を指定できない。
- [x] AC7: 実保留IO/応答喪失/closed画面/停止/IO失敗で、accepted仕事とleaseを保持し、既知の操作結果を同sessionで読める。結果不明を未実行と推測せず、重複・期限・容量も有界。
- [x] AC8: 実Rust/Node peerと認証HTTP、既存controller/管理API/Vueの関連回帰、root静的検証、committed外部smoke、fresh finalと必要な再reviewを通す。未検証の穴は明記し、親T7全体を完了にしない。

## 未確定事項 / 確認したいこと
researchで、現在ファイルの競合/安全な保存・controller write trackerと失効境界・project rootの確定・既存結果journalへ接続できる範囲を一次codeから確認する。保存core/APIの適切な分割、結果と失敗分類、未知状態でのrun扱い、保存可能なpermission/初期directory作成の具体条件はdesignで定める。利用者の既承認方針内で自律判断し、実際に方針確認が必要な場合だけ質問する。
