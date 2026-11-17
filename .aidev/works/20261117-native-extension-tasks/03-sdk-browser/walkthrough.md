# レビューガイド: current task SDK・作者・served Vue

## 変更概要 / 目的
両言語のSDKから現在の5methodsを呼び、指示の準備と開始確認、取消と状態確認をstatic formで行う。実現在provider/PTYと同session GUIへ接続し、未確定の取消や遅い応答を新しい開始として扱わない。互換reader/Node版引継ぎは含まない。

## 処理フロー
```mermaid
flowchart LR
 A[実helloで現在method確認] --> B[bounded request snapshot]
 B --> C[prepareだけを送信]
 C --> D[選択kindとpathの応答照合]
 D --> E[利用者の開始確認]
 E --> F[known IDを一回送信]
 F --> G[ID一致とstrict Status]
 G --> H[手動status または取消intent]
 H --> I[current faceと世代だけを更新]
```

## 主要箇所
- Rust `src/task.rs` はCore DTO、Node `src/task.mjs` は同じ有限値/nullable/state/effect/cancel関係を検査する。input16KiB/status32KiB、選択kind/path・既知IDの照合をSDK境界に置く。
- `examples/task.rs` / `task.mjs` は一回の操作future/promiseとイベント受付を分け、対象変更を処理できる。Rust generationとNode captured face objectに遅い結果を束縛する。新しい面へ古いReadyを渡さない。
- sticky取消intentと返答待ちは別。取消後のReadyはStart不可、明示Status成功後は取消の明示再要求だけを許す。Startはunknownでも再送せず、known IDを残す。
- 共通 `task.html` はnative form/label/select/input/buttonだけ。Rust template置換は一回走査で、入力に含まれるmarkerを再展開しない。面を閉じても最近8件の最後に確認したIDをrun内で保持する。
- `entry-static.ts` のfixed producerはtrusted非composition Escapeを既存Bridgeへ送り、closeでlistenerを外す。Host/current headの仕組みを再利用し、author script/新port/protocolを作らない。
- browser harnessの環境overrideは子processだけ。新4casesはprivate HOME/PATHの明示fake CLI、実Entry/Authority/WS grant/HTTP/PTY/served Vueを使い、成功やframe-readyを捏造しない。

## 検証と残る範囲
coding時のunique452（Rust49/Node64/作者10/Web308/browser21）、31有効負対照。Taskcheck4件（T3 must1修正R2zero）/cross0。正式testのcommitted外部--tasks/--server smokeとfresh finalはtest-result.md/review.mdへ記録する。

Static Escapeは実browser失敗と修正前の新回帰失敗を先に保持した。isTrustedを外したactual buildでも合成Escapeで失敗し、source/bundle exact復元後にserverまで再buildした。

この子だけで親12ACを完了としない。親全結合と上位T7 operator/task.prompt/desktop、T8以降、他OS/正式PSS/RSS/CPU/配布は残る。`started`はOS起動指示の成功であり、モデルの準備・作業完了ではない。
