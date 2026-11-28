# レビューガイド · SSH先の端末内PNG

## 変更概要と目的

通常ログインのWebから選択したLinux SSH先の端末で、既存のセル指定iTerm2 PNGを文字と同じ位置に読む。履歴と同runの再購読・物理再接続から入力へ戻れることを受け入れる。PNG上限・wire・能力広告は既存のまま。独立TUI、専用窓の画像要求、Kitty/Sixel、他OSはこのworkに含めない。

## 重要な箇所

- `crates/server/src/runtime/ws.rs::PaneSubscribe`: 画像optinを通常のTerminalClient actorにも認める。既存のactor admission、lease grant、現在pane/runのObserveを経た購読だけに画像を添える。別roleや省略/falseは拡張しない。Aの中継に新しい画像取得経路を作らない。
- `web/src/client.ts::{open,receive,view}`: WSを作った時点のbindingとepoch、entry/run、描画呼出しの期限・所有を組み合わせ、通常・仮・handoverと可視面の引継ぎへ同じcurrent関数を届ける。新snapshotが来た可視引継ぎは最新で再試行する。
- `web/src/components/TerminalPane.vue::apply` / `web/src/terminal-images.ts`: 文字を描く前後でcurrentを確認し、最初の画像採用とpaintは同期。文字を始めてから失効した場合は最新applyだけが画像をclearする。採用後rAFは一時handover tokenではなく受理済みsnapshotとNativeDisplayの現在を確認する。
- `web/src/terminal.ts::NativeDisplay::paint`: D6の実配布不具合修正。nativeの頭部除去をwidgetの容量trimだけで再現できない場合に再構築する。通常の容量上限では差分描画を維持し、残る行の選択を失わない。実seq4/5と実xtermの回帰を読む。

## 受信と描画

```mermaid
sequenceDiagram
  participant B as SSH先のPTYとモデル
  participant A as 既存のSSH中継
  participant C as Web Client
  participant T as 文字と画像の描画
  C->>A: 現在pane/runを画像optinで購読
  A->>B: 現在actor/leaseで通常WS
  B-->>C: 有界な文字行とPNGのcommit
  C->>T: snapshotとcurrent関数
  T->>T: current確認、文字writeを待機
  T->>T: current確認、同期画像採用
  T-->>C: その呼出しの採用結果
  C->>B: 現在WSでACK
```

## 検証と境界

T1の実Muxは2PNGで64KiB超のフレームを送り、ACK/非応答・realm回収と別端末の継続を確認する。T2は描画の所有guard4箇所とD6の履歴条件をproductionの負対照で検証する。T3は同じUUIDに別の画像を持つA/Bを実PTYとOpenSSHで動かし、ブラウザーの画素・現在文字・送受信・フォーカスを根拠にする。試験補助socketの成功を利用者表示の代わりにしない。

試験中の前提修正と製品不具合D6は `test-result.md` で区別している。error-contextはfixture停止後に採取される場合があるため、失敗原因の判断には停止前catch内DOMと実フレームを使う。配布候補・外部起動・最終レビューの結果は同文書の最新節で確認する。
