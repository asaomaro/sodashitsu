# 要件: 現在の拡張登録をVueから編集する

## 背景 / 課題
native-sodashitsu T7の登録保存・認証APIはnative-extension-registration-editで完了した。利用者が設定ファイルを直接編集せず登録する画面はまだない。既存の拡張管理は実行状態・ログ・有効変更・承認を提供する。本workはその次の登録編集導線を担う。charter.mdは存在しない。

## 目的 / ゴール
新規利用者が画面で現在の保存先と登録を確認し、Rust/Node拡張を追加・更新・削除できる。競合、不正な既存ファイル、保存失敗・結果不明を区別し、他登録・承認判断・受理済み処理を失わず継続利用できる状態。

## ユーザーストーリー
- US1: 利用者として、userまたは開いているworkspaceのprojectの保存先と現在文書を確認したい。別の範囲へ意図せず保存しないため。（AC1, AC2）
- US2: 利用者として、Rust/Nodeの登録内容をすべて確認し追加・編集・削除したい。手作業でファイルを開かず、他登録や承認を変更しないため。（AC2, AC3, AC4）
- US3: 利用者として、競合や通信断後にも保存結果を確認したい。結果不明な更新を二重実行しないため。（AC4, AC5, AC6）
- US4: キーボードや狭い画面を使う利用者として、端末に入力を漏らさず編集を完結したい。（AC7, AC8, AC-I1–AC-I5）

## スコープ
### 対象
- 現行user/project read/edit/operation APIへ直接接続するVue typed clientと登録編集画面。
- 現在の保存先/root・missing/ready/invalid/unreadable/unsafe診断、単一Entryの追加・置換・削除、Rust/Nodeの入力例と全fieldの編集・確認。
- source versionによる競合、既知operation IDとfile effect/cleanupを含む結果、不明時の再照会と明示再読取。
- 実Rust/Nodeと認証HTTP/WS、現在の拡張管理/端末の回帰、操作・アクセシビリティの実browser検証と文書。
### 対象外
- backendの新しい保存先/API/権限や旧wireへのadapter、初回移行・互換reader・本体converter。
- current package/配布/SDK、拡張の業務service/専用view、残workspace/agent/desktop/mediaはnative親の後続。
- この画面でのproject自動承認。既存の承認管理を別操作として利用する。
- 正式PSS/CPU/latency・他OS実機受入。前leafの検証範囲を拡大して主張しない。

## 機能要件
- userか現在のworkspace UUIDのprojectを明示選択する。任意root/pathを入力やAPI targetとして信用しない。保存先はreadが返す表示用情報を確認する。
- 現在文書の他Entryと順を維持する単一操作を行う。Replace/RemoveのIDを変更せず、ID変更は追加・削除で明示する。全current fieldsを欠落なく編集・確認する。
- 不正・読込不能・unsafeな現在ファイルを空文書として扱わず保存を許さない。未保存の入力を自動更新で上書きしない。保存確認の対象/version/入力を固定し、対象変更時は確認をやり直す。
- 新しいuser有効登録は実行対象になること、projectの新内容は承認が別途必要なこと、更新・削除で対象runが一時停止し得ることを確定前に伝える。
- 応答喪失・画面close・切断・再接続でも受理済み操作IDを保持し、更新は自動再送しない。既知IDの結果照会のみ再開する。404/期限・再起動による結果消失を未実行と扱わない。
- 表示を閉じたら不要な読取を止め、session失効時はprivate内容/結果を消す。遅い結果で新しい対象やfocusを上書きしない。保存先選択や再読取は明示操作を基本とし、boundedな結果観測を行う。

## 非機能要件 / 制約
full/autonomous aidev。状態・protocol・保存結果を扱うtaskに独立taskcheck、最後にcross/fresh final、修正は負対照と独立再点検。各task local commit、途中push/PRなし。元repo/固定参照/実state/稼働serverは不変更。入力・応答・保留観測は既存の有限な上限に従い、DOMへ登録内容を文字として出す。backendへ旧形式や新しい互換層を足さない。

## 完了条件 (受け入れ基準)
- [x] AC1: 実隔離serverでuser/projectを選び、root/path・現在登録・missingと固定診断を確認できる。readだけで初期化・保存・run再起動しない。
- [x] AC2: 実Rust/Node登録を追加・編集・削除し、全current fields/Unicode/引数・views等を確認でき、他登録・順序を維持し、通常restart後も保存を利用できる。
- [x] AC3: 全Entry/保存先/操作の確認後だけ送信し、IDの一致・不正JSON/byte上限・scope制約はcurrent APIで検証する。重複JSON key等をクライアントで黙って正規化して保存しない。
- [x] AC4: 古いversion/手動変更・workspace消失/変更・不正ファイルを診断し、入力を自動再送・意図せず上書きしない。project保存だけで承認されず、現在の承認管理を退行させない。
- [x] AC5: 保存中/成功/no-op/失敗/拒否/取消/期限/不明とfile effect/cleanupを区別する。応答喪失/close/reopen/reconnect後は既知IDを照会し、404等を未実行の証拠と扱わない。
- [x] AC6: read/edit/recordのcurrent shape・domain・対象/ID/version照合と上限を検証する。実same-session WS headerを使い、session失効時にprivate内容を消し、閉じた画面の遅いreadを適用しない。
- [x] AC7: 開く/閉じる・戻る・確認/取消・focus復帰・Tab/Shift+Tab/Enter/Space/Escape・狭い画面を実browserで確認し、背面端末へ入力を漏らさない。
- [x] AC8: frontend静的/単体、実Rust/Nodeのbrowserと既存回帰、committed外部smoke、fresh finalと必要な修正再点検、利用手順を揃え、native親T7の残scopeを維持する。

## 相互作用の受け入れ基準
- [x] AC-I1 開閉: 入口→範囲選択/一覧→追加/編集/削除→確認→結果、戻る・閉じる/Escapeで離脱できる。保存前の閉鎖は送信せず、保存後の閉鎖を取消成功と扱わない。
- [x] AC-I2 確定/取消: 保存先・対象・完全なEntry・実行/停止の影響を確認し、取消では保存しない。競合/結果不明から自動再送しない。
- [x] AC-I3 キーボード: 一連の流れをTab/Shift+Tab/Enter/Space/Escapeで操作できる。JSON等の入力欄のEnterを勝手に確定にしない。
- [x] AC-I4 focus: 開いたら画面内へ、戻ると元操作へ、閉じると入口へ復帰する。対象消失や結果の遅延でbody/背面端末へ落とさず、後の操作のfocusを奪わない。
- [x] AC-I5 入力所有: キー/ホイールを背面へ渡さず、390px幅でも保存先・入力・確認・結果・操作へ到達できる。既存pane選択/再接続/管理dialogを退行させない。

## 未確定事項 / 確認したいこと
researchで既存client/validator/manager/App/dialogの所有とJSON parser、現行backend契約、実browser fixtureを一次codeから確認し、入力と結果観測の最小構造を決める。既承認方針内は自律判断し、実際に利用者の方針判断が必要な場合だけ確認する。
