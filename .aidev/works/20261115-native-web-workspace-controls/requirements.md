# 要件: Webからタブ・ペインを整理する

## 背景 / 課題
親native-sodashitsuのT6継続。native-workspace-operationsで認証済み構造操作が揃ったが、基本Web画面はflatなペイン一覧だけで利用者がタブ追加・分割・個別closeを依頼できない。

## 目的 / ゴール
利用者がブラウザだけで作業をタブへ整理し、端末を分割・選択・個別終了でき、操作対象と取り消しの結果を理解できる状態。

## ユーザーストーリー
- US1: 利用者として同一workspaceのタブを切り替え、新しい端末を増やしたい。なぜなら別の作業を見失わず並行できるから。（AC1, AC2）
- US2: 利用者として対象の名前・順序を変え、不要なpane/tabを閉じたい。なぜなら残す作業を止めずに整理できるから。（AC3, AC4）
- US3: キーボード利用者として全操作を行い、取消や通信障害でも入力を誤送信したくない。なぜなら端末作業を安全に続けられるから。（AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5）

## スコープ
### 対象
- 現在選択されたworkspaceのタブバー、現在tabのペイン選択、タブ追加と右/下分割、ペイン/tab個別close。
- tab/pane名変更、tab順を前/後へ変更。
- 現在の単一端末描画と構造APIの結線、検証・エラー表示・切断時の扱い。
### 対象外
- 複数ペインの同時空間描画、splitつまみ/zoom表示。次のleafへ残す。分割済みpaneはこのleafでは選択して1枚ずつ表示する。
- グループ、workspace移動、画像/ファイルペースト、ask/display等の親T6残項目。
- Node形式/API互換・設定初回引継ぎ。認証・terminal engineは既存nativeを維持する。

## 機能要件
- タブ名とpane数、現在tab/paneが判別でき、他のクライアントのfocus更新で端末選択を勝手に変えない。
- 追加/分割時は対象とcwd/programを提示し、利用者が確定してから起動する。成功後は新paneを選択する。
- closeはpaneまたはtabの対象・停止される端末を明示して確認。取消は変更なし。確認したtab内のpane集合が変化した場合は終了せず、確認内容を更新して再確定を要求する。最後のcloseは空sessionへ戻る。
- 名前・順序は対象UUIDに対する現在intent、結果不明を自動再送しない。切断や対象消失を通知する。

## 非機能要件 / 制約
- 既存の初回paint準備/IME/clipboard/keyboard/mouse、auth/再接続/入力queue境界を保持する。
- 数十fileを超える前にleafを分ける。root実装、重要taskcheck、cross/fresh final、タスクごとlocal commit。最後のみpush。
- 実fixtureのDOM/ブラウザframe/PTY状態で受入。390px幅とdesktop、tab順/焦点/ダイアログを操作して検証。

## 完了条件 (受け入れ基準)
- [x] AC1: タブ/ペイン一覧で現在位置を示し、tab切替とpane選択で対応する実端末が表示される。他client focusは現在選択を奪わない。
- [x] AC2: ブラウザからtab追加/右下分割を確定して新paneへ入力でき、取消では構造もprocessも増えない。
- [x] AC3: tab/pane名称とtab前後順を変更でき、失効した対象/anchorを拒否し失敗を表示する。
- [x] AC4: pane/tabの対象確認からcloseし、非対象PTYを継続、最後のcloseでは空sessionへ戻る。取り消しで元の状態を維持する。
- [x] AC5: clientは結果shapeを厳密に検証し、切断・遅延・対象消失・起動失敗を誤成功/自動再送にせず、受理済み操作をダイアログ閉鎖で放棄しない。
- [ ] AC6: 関連unit/typecheck/build/実browser/外部committed smoke/fresh final/local commitsを完了し、親T6の未完了範囲を記録する。

## 相互作用の受け入れ基準
- [x] AC-I1 開く / 閉じる: タブバーと選択paneの明示ボタンから操作を開き、取消/Escapeで閉じる。未確定入力を保存しない。
- [x] AC-I2 確定 / 取り消し: 追加/分割/名前はform確定、closeは対象を示す確認で確定。送信後に閉じても処理中状態と最終結果を画面へ残す。
- [x] AC-I3 キーボード: タブ切替/追加/分割/名前/並べ替え/closeをキーボードだけで通す。tab列の矢印/Home/End/確定の扱いを標準パターンに合わせる。
- [x] AC-I4 フォーカス: 開いたら入力欄（破壊操作は取消）、閉じたら元ボタンまたは残存する操作/端末へ。端末は初回paint後にのみ入力可能。
- [x] AC-I5 分離: dialog/tab操作のキー・IME・wheelをPTYへ流さず、390px幅で操作が画面外に隠れない。

## 未確定事項 / 確認したいこと
UI標準のtabキー操作と現行clientの取消/選択の所有をresearchで確認してdesignへ固定する。charterなし。ユーザー判断が必要な事項なし。
