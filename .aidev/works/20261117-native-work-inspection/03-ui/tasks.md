# タスク: current Vueの規約・スキル参照

## 実装方針 / scope
親tasks T3が凍結したcurrent Vue/modal/browser/恒久smoke slice。入力の正典は親requirements AC1/AC3〜AC7/AC-I1〜I5、親design「インターフェース / データ構造」「Vueの振る舞い」、architectureのVue各module、decisions D2/D3/D7〜D9。02-runtimeはreview承認済みで実POST inspect/readを提供する。再splitしない。operator/agent起動/machine/CLI/desktop/互換reader/任意root追加は実装しない。

## 作業順序と依存関係
strict DTO/actual bounded HTTPとreadonly intent ownerを先に実装し、native modal/Appで各publicationと現在選択へ接続、最後にactual served browser/恒久smoke/利用文書を閉じる。下の依存行を正典とする。

## リスク / 留意点
候補を実CLI enabled/起動権限と表示しない。readonly textでHTML/Markdown/commandを評価しない。file write用Document/保存ownerには混ぜない。one actual requestをsettlementまで所有し、cancelやcloseを実完了と見なさない。kind/refresh/item/resourceのlatest intentだけを採用。全Source publicationをVueのcoalescing前にobserveしてPJ ABAを検出し、無関係workspaceの更新で捨てない。PJ/接続/失効/期限でstale表示とmanual refresh、新PJへの自動inspect無し。focusはopen/closeの一回だけ、結果/失敗/late更新は奪わない。aria-disabledは実handlerもguardする。modal中のIME/PTY/input/paste/wheel/shortcutsを管理画面境界へ含め、閉じた後に再送しない。

## テスト方針
root実装/一次既存source読解、重要protocol/非同期状態/操作はtaskcheck、doc/test-onlyはcross、全差分fresh final/修正再review。strict JSON/UUID/source/metadata/hash/correlation/有限response/固定errorのunitと、actual promiseをgateしたlatest/ABA/one request/close/expiryのunit。browserはprivate HOME/PATH/cwd/config/PJ/port/fixture、system adminが実在すれば走査前fail。served production Vue（web build完了→Rust binary再build完了→ブラウザ開始）を使い、合否はDOM/focus/実clipboard/ブラウザ要求・送受信frameで観測。遅延は実API responseの保持で作り、架空grant/別WS到着による画面同期や固定sleepだけの合否判定をしない。重要guardは一箇所変異→actual build→named failure→exact bytes/SHA復元、生log保持、変異中の別edit/build/review無し。全体testの理由ない二重実行無し。各task local commit/途中push無し。

## タスク
- [x] T1: strict current DTO/actual bounded HTTPとone owned inspection clientを実装する
  対象: research A5/A7、architecture work-inspection.ts/work-client.ts（新）、web/src/client.ts::http/fileObservation/epoch、files.ts::filePath/fileText/fileHash、apps.ts::appJSON、protocol.ts::object/uuid/text、web/tests/{work-inspection,work-client,work-transport}.test.ts（新）
  依存: なし
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I2, AC-I4
  検証: strict current request/reply/optional/duplicate/source/件数/metadata/hash/ID/path correlation/fixed error、bounded real fetchとepoch、latest intent/one actual promise/close/dispose/current PJ publication/ABA/無関係更新/expiry/no auto resend。公開protocol/非同期状態なのでtaskcheck対象。
- [x] T2: native dialogとAppの現在PJ・publication・focus・PTY境界を接続する
  対象: research A6/A7、architecture WorkInspection.vue（新）、web/src/App.vue::managementOpen/state hook/syncFiles/phase watch/導線、components/WorkspaceFiles.vueのnative dialog focus pattern、対応実browser smoke（work-inspection-ui.spec.ts/専用harness/config新、T3で拡充）
  依存: T1
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: workspace/PJ/種別/出所/期限/partial、規約/skill選択/plain body/resource/back/明示refresh、PJ未設定案内、native keyboard/IMEとfocus復帰、late focus非奪取、open/close/auth/disconnect/PJ変更時のcurrentness、管理画面中のPTY/input/paste/wheel/shortcuts隔離。操作/非同期状態なのでtaskcheck対象。served実挙動はT3でも検証する。
- [ ] T3: actual served browserの受入・回帰・恒久smokeと利用文書を追加する
  対象: research A6/A7、web/tests/harness.ts/files-harness.tsのprivate fixture pattern、新work-inspection-harness/spec/config、scripts/smoke --work-inspection、docs/work-inspection.md（新）/必要な既存利用手順リンク、web/dist（actual build生成物）
  依存: T1, T2
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: actual private FS→session/PJ API→served Vueのkind/list/rule/skill/resource/back、partial/changed/error/refresh、keyboard/copy/IME/focus/PTY frames、実応答を遅らせたkind/close/PJ ABA/無関係publication/切断・復帰、bounded request回数と非再送、関連Vue/端末回帰、重要guard負対照、committed独立target恒久smoke。tests/docs/generated assetだけのためtask単独taskcheck無し、cross/fresh final対象。親の子横断統合と他OS/正式性能は未検証の穴へ残す。
