# タスク: 登録editorを現在APIへ接続

## 方針 / split判定 / 順序
12–16product filesの小〜中規模で、同じeditorを完成させる不可分の変更。subtaskは作らずT1→T2→T3、taskごとlocal commit。current backend/保存/権限は変更せず、rootが実装・一次source確認、独立contextが点検。全task完了後も途中push/PRはしない。

## リスク / 留意点
raw Entryをparse/stringifyで黙って変えない。source versionと承認digest、画面closeとaccepted取消、file effectとrun一時停止を区別。新namespaceのstrict validatorは旧Controlを緩めない。再open/reconnectで累計poll予算resetや草稿の新versionへの再bindをしない。stage切替/focus/queued close・survivor guard・背面入力blockingを保持。

## テスト方針 / 点検対象
T1とT2はprotocol/非同期所有/入力安全の重要taskで独立taskcheck。T3の追加test/docs/configだけはcrossへ（product修正を行う場合はT3の重要点検も追加）。全task後cross、正式testでcommitted外部worktree/独立Cargo targetのweb build→全18smoke（新規+既存browser全数）、fresh finalと修正差分再review。frontend単体/typecheckは変更後に実施、同じコードの理由ない再実行を避ける。元からのE2E失敗切分けは各枝2回まで。修正負対照は実build・指定failure・厳密復元・再build正対照、排他中は他edit/build/reviewerを重ねない。

## チェックリスト
- [x] T1: current登録型・raw送信・strict clientを実装する
  対象: research A1/A2/A3/A7、design「型 / validator / API」、architecture Model/Client、web/src/registrations.ts（新規）、extensions.ts registration export、client.ts API、web/tests/registrations.test.ts（新規）/client.test.ts
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5, AC6
  点検: 重要taskcheck。source/recordのpositive/contradiction/unknown/limit/domain、raw duplicate/overflow/Unicodeのexact body保持、immutable ID/対象/version、実connection header/epoch/読取取消/応答喪失・無再送、既存Control regressionをfrontend unit/typecheckで確認。
- [x] T2: editorとAppの入力所有を接続し実操作を検証する
  対象: research A4/A5/A6/A8、design「editor」「所有」「focus」、architecture Editor/App、web/src/components/RegistrationEditor.vue（新規）/App.vue/style.css、web/tests/registrations-browser.spec.ts（新規）、web/playwright.config.ts
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: 重要taskcheck。実isolatedRust/Node/server/WSでCRUD/順序/current restart、project承認が別、manual競合/不正非修復、close/reopen/遅いreply/reconnect/既知ID、draft/version無再bind、累計30poll→手動1回、session消去、keyboard/focus/390px/背面PTY入力非漏洩。T2では新specの関連caseだけを実行し全既存browserは正式testへ。
- [x] T3: 結合の不足ケース・利用手順・恒久smokeを整える
  対象: research A6/A8、design「検証 / 起動確認」、web/tests/registrations-browser.spec.ts/既存spec、docs/extensions-registration.md、.aidev/config.yml smokeTimeoutSec、work内external-smoke-driver/test-result/walkthrough、native親T7/progress（後者更新はdeliver）
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: cross R1のcanonical→prettyサイズ境界修正に伴いT3も重要taskcheckへ追加。修正対象はRegistrationEditorの編集/削除控えの共通整形だけ。その他test/docs/configはcross。新specを--webの恒久対象とし、累計browser時間を有限420秒へ。正式test/fresh review/deliverの成果物とnative親の残scopeもこのtaskで引き継ぐ（coding時は実装と対象試験まで、正式工程は後続）。全体testを二重に流さず、受入結果/失敗生出力/skipは正直に記録。
