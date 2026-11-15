# 要件: タブ内の複数ペインを同時表示する

## 背景 / 課題
親native-sodashitsuのT6継続。Webのタブ/ペイン操作は5efd4e7で受入済みだが、表示は選択した1端末に限られる。分割したエージェントの出力を同時に追えず、現在のlayout/ratio/zoomを画面へ反映できない。

## 目的 / ゴール
利用者が同じtabの複数のエージェントを同時に見て、意図した端末へ入力し、配置と表示面積を調整できる状態。画面切替や通信障害で入力先を取り違えず、不要な購読/描画資源を残さない。

## ユーザーストーリー
- US1: 利用者として分割した端末の出力を同時に追いたい。なぜなら並行する作業の待機/完了/質問を見落とさずに済むから。（AC1, AC2）
- US2: 利用者として入力先・面積・拡大を切り替えたい。なぜなら作業に応じて注目する端末を使い分けられるから。（AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5）
- US3: 利用者として切断・tab切替・終了でも入力や端末を失いたくない。なぜなら動いているエージェントを信頼して継続利用できるから。（AC5, AC6, AC7）

## スコープ
### 対象
- 現在のnative layout（右/下、入れ子、比率、UUID）に沿ったactive tabの複数端末表示。
- 個別のsnapshot/差分/ACK/入力/resizeと接続・run所有、現在のプロトコル予算に合う複数購読。
- 選択中paneの明示、各paneへの入力/コピー/既存IME等、分割比率の変更と拡大/復帰。
- tab切替/close/通常restart/再接続による購読の切替と解放。選択した1枚専用の内部処理は同時表示へ置き換える。
- 1/9/32の実paneで結線を確認し、現在の全64pane上限内の通常layoutを扱う。上限/観測予算を超えた場合は明確な失敗表示と入力抑止。
### 対象外
- 画像/ファイルペースト、ask/display/全設定、agent graph等の親T6/T8残scope。
- 複数tabの同時描画、別workspaceへのpane移動、TUI/desktop、3OS実機、正式性能比較。
- Node wire/旧client/旧保存への互換adapterや初回引継ぎ。

## 機能要件
- active tabの各paneが対応する出力を持ち、背景paneの出力更新で入力先が変わらない。
- 選択したpaneのみに利用者の入力を送り、pane/run/connectionを確認する。tab/zoom切替時の未送信入力を別paneへ送らない。
- ratio変更/拡大は既存current操作の意味に沿って通常保存できる。取消は未確定の見た目を戻す。
- 他clientのfocus更新のみでローカル入力先を変えない。layout変更で入力対象が見えなくなる場合は入力を止め、可視な状態を明示する。
- 多数paneで壊れたframe/観測不能/起動終了/再接続を区別し、描画完了前のACKや入力を行わない。

## 非機能要件 / 制約
- Rustが唯一のPTY/端末応答所有者。ブラウザは現在のsemantic snapshotを描画し、アプリの生VTの処理を重複させない。
- 常駐Nodeを追加しない。購読/queue/row cache/描画量に上限を持ち、非表示paneの配信・不要cacheを解放する。
- 既存のaccepted intent/認証/Origin/run fence/確認pane集合の照合と再確認を維持する。
- 数十product filesを超える前にleaf分割。root実装、重要taskcheck、cross/fresh final、taskごとlocal commit、最後のみpush。
- 実fixtureのDOM/ブラウザframe/PTY状態で検証。正式な軽量比較をこの結線試験で代用しない。

## 完了条件 (受け入れ基準)
- [x] AC1: right/down/nested layoutの同tabで全paneの実出力を対応する領域に同時表示し、実DOM寸法とmarkerで識別できる。
- [x] AC2: 9/32実paneで旧8購読境界を跨いでも初回表示・差分・ACKが成立し、64上限内の通常layoutを扱う。queue/容量上限は明示的に検証する。
- [x] AC3: focus/mouse/keyboard/pasteを正しいpane/runへ送り、他paneへの誤送信/旧入力再送/描画前入力を防ぐ。既存IME/clipboard/history/terminal modeの試験を維持する。
- [x] AC4: ratioとzoom/復帰がcurrent APIと通常保存へ反映され、キーボード/マウスで操作と取消ができる。
- [x] AC5: tab切替/終了/対象消失/通常restart/再接続で古い購読・callback・cacheを解放し、動作中PTYを暗黙に止めず、同UUIDの明示startを維持する。
- [x] AC6: auth失効/壊れframe/遅延描画/観測予算超過を安全に扱い、入力先や結果を誤認しない。close確認集合の変化も引き続き終了前に拒否する。
- [ ] AC7: 関連unit/型/build/実browser、committed外部smoke、fresh final/local commitsを完了し、親T6の未完了範囲を記録する。

## 相互作用の受け入れ基準
- [x] AC-I1 選ぶ: paneの領域/見出しとpane selectorから入力先を選べる。選択の印が見え、背景出力で変わらない。
- [x] AC-I2 調整/取消: 分割線を動かして比率を確定し、Escape/取消で未確定状態を戻す。拡大/復帰の対象を明示する。
- [x] AC-I3 キーボード: pane選択・比率・拡大/復帰をキーボードだけで通す。端末入力と画面操作のキーを分離する。
- [x] AC-I4 フォーカス: 新paneは初回paint後にのみ入力可。遅いstatus/paint/比率の応答で後から選んだpaneやUI focusを奪わない。layoutで非表示化された旧入力を新paneへ漏らさない。
- [x] AC-I5 表示領域: 390px幅/desktop、深いsplit/zoomで操作を失わず、pane枠・分割線のキー/ポインターをPTYへ流さない。

## 未確定事項 / 確認したいこと
複数購読のtransport予算・ACKとDOM mountの順・選択/可視状態の関係をresearch/architectureで確定する。既存のsingle Clientは置換対象であり移行adapterを残さない。charterなし。現時点でユーザー判断が必要な事項なし。
