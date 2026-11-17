# レビューガイド: current規約・スキル参照UI

## 変更概要 / 目的
実session/PJのreadonly APIを使うstrict clientとnative dialogを接続した。候補一覧・規約・本文・相対資料を表示し、実CLIの有効化や実行許可は推測しない。通信所有・publication・modal操作の責務を跨ぐため、本ガイドを残す。

## 重要ポイント
- `web/src/work-inspection.ts`: strictなcurrent DTO/JSON/source/ID/metadata/hash。snapshotと本文のschemaを分け、validated値をfreezeする。本文は原文UTF-8のSHAを検査し、DOMの改行表現と混同しない。
- `web/src/client.ts::workInspect/workRead`: 既存のbounded HTTPをreadonlyとして使い、実fetchとSHAの完了後もconnection epochと相関IDを照合する。session cookieはブラウザのsame-origin機構に委ね、GUI grantを作らない。
- `web/src/work-client.ts`: 実promiseは一つ、待ちintentは最新一件。cancel/close/disposeも実settlementまで所有し、古いresultを採用しない。全publication/PJ往復・接続・期限でstaleにしてmanual refreshを求める。
- `web/src/App.vue`: state hookのwork.observeはVueのまとめ処理前。syncWorkはstate/phase/選択/開閉へ接続する。logical modal openへ接続し、browser tabの復帰だけではinspectを送らない。managementOpenで既存PTY操作を止める。
- `web/src/components/WorkInspection.vue`: native dialog、通常のselect/button/search/readonly textarea。busyのaria-disabledに実handler guardを伴わせ、異なる最新intentはowned clientへ渡す。focusはopen/closeだけで動かし、late結果で動かさない。hidden openerは現在の可視操作へ戻す。IME/Escape/copy/paste/wheelをmodal内に保つ。
- `web/tests/work-inspection-harness.ts`: 最初のprocessからprivate HOME/PATH/cwd/config/state/PJ/port。system admin実在時は開始前fail。source変更は実welcomeからのAPIで前提を作り、UI判断はDOM/focus/clipboard/ブラウザ要求・framesから行う。
- `scripts/smoke --work-inspection`: Core/runtime/API/binaryとVue unit/buildを実行し、Rust embed再build完了後にserved browserへ進む。古いembedと新しいdistを混ぜない。

## 処理フロー
```mermaid
flowchart TD
 U[明示open / kind / refresh / item / resource] --> O[latest intent owner]
 O --> H[one actual readonly HTTP]
 H --> V[strict response / raw hash / correlation]
 V --> G[connection / PJ generation / current intent / expiry]
 G --> D[plain text / native dialog]
 S[各publication / phase / close / dispose] --> C[古いintent失効 / observer cancel]
 C --> H
```

## 検証 / 残る範囲
重複除外551 unique、skip0。うちVue411、新browser14、関連file15/端末4、外部依存Core/runtime/file107。18 logical policies/19actual negatives、source/assets exact復元。committed独立target恒久smoke172 unique+actual binary pass。全taskcheck/cross/fresh final0。

親のglobal規約/物理PJ等の横断受入へ進む。operator/agent/machine/CLI/TUI/desktop/残Rust移行、他OS/正式性能は未完了。実HOMEや稼働serverを使う検証ではない。
