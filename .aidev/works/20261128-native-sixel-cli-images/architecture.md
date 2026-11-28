# 構造設計 · Sixel の所有・実セル寸法・表示確定

## 構成と責務

同じ PTY owner 内で、VTE が DCS の開始・終端を認識し、kernel の `Term` が1件の Sixel 本文と画像の確定を所有する。`Session` が現行の実セル寸法と palette を提供し、Web は既存の resize と PNG セル配送を使う。 [設計](design.md) [現行接続の調査](research.md#現行-rust-への接続と影響範囲)

| 境界 | 型と責務 |
| --- | --- |
| `third_party/vte/src/ansi.rs` | `ProcessorState` に private `DcsCommand { Idle, Status(StatusRequest), Sixel, Discard }`。`Performer` は借用したこの状態へ routing するため、入力分割と同期再生でも選択を保つ。`Handler::{sixel_start(background: SixelBackground) -> bool,sixel_put(u8),sixel_finish(),sixel_cancel()}` は既定では開始を拒否し、他は no-op。`SixelBackground` は `Current`／`Transparent` の2値。 |
| `third_party/alacritty_terminal/src/term/{mod,sixel_graphics}.rs` | `Term` の private `Option<SixelFrame>` は本文、固定期限、開始時の `ImageContext { cell_width, cell_height, background: Option<Rgb> }` を所有する。色の `None` は透明専用で、必要な背景が解決できない場合はフレームを作らない。geometry は `Term::set_sixel_cell_pixels(Option<(u16,u16)>)` から渡し、各成分の正値を保証する。`80/8452` は既存 `PrivateMode::Unknown` の raw 値を先に分岐し、2つの内部フラグで受付を制御する。 |
| `term/{sixel_graphics,inline_image,kitty_graphics}.rs` | 本文の検査は private `RasterLayout`（元幅・元高、padded 幅・高さ、配置列・行）を返す。描画はこの layout で RGBA を割り当て、private の共有 `encode_rgba_png(width, height, rgba: &[u8]) -> Option<Vec<u8>>` で PNG にする。境界の完成値は `CompletedImage { png, cols, rows }`。既存 Kitty の完成値も同じ型へ置き、`InlineImages` に検査済み PNG だけを渡す。 |
| `crates/terminal/src/{lib,events,live}.rs` と kernel `event.rs` | 既存 `EventListener` に同期 palette read `host_color(index: usize) -> Option<Rgb>` と Sixel の開始・確定時に使う `graphics_healthy() -> bool` を既定付きで追加する。`EventSink` は前者を `State.context.palette.color`、後者を既存の poison 判定へ接続する。両方とも値をコピーして mutex を解放する。既存の native query・応答形式は現行経路を使う。 |
| `web/src/{resize,components/TerminalPane,components/PaneView,components/WorkspaceSession,components/AgentTerminalWindow}` | ローカル型 `ResizeObservation { size: Size, snapshotGrid: readonly [cols: number, rows: number] }` を渡す。`ResizeScheduler::resize(pane, run, observation)` と `view(owners, connectionEpoch)` で現在の対象を決め、`Client::resize` へは従来の4値だけを渡す。 |

## 入力、取消、確定の順序

```mermaid
flowchart LR
  Hook[Performer hook q] --> Admit{Term が開始を受理}
  Admit -->|可| Pending[Term が本文と期限を保持]
  Admit -->|不可| Ignore[既存 DCS 境界まで読み飛ばす]
  Pending -->|完全 ST の unhook| Check[保留を take し health・期限・寸法・予算を確認]
  Pending -->|cancel・期限・resize・失効| Ignore
  Check -->|成功| Commit[PNG 資産に登録して既存セルへ配置]
  Check -->|失敗| Free[保留を解放して文字処理へ戻る]
```

- `hook` は `$q` を従来の status、Sixel のスカラー `q` を `sixel_start`、その他を `Discard` にする。`put` は現在の選択にだけ渡す。`cancel` は `mem::take` で先に `Idle` にし、選択が Sixel の場合に `Term` を取消する。その後の `unhook` は何も確定しない。正常 `unhook` も先に `Idle` へ戻し、取り出した status または Sixel を一度だけ終了する。
- `sixel_start` は既存 Kitty の期限を処理してから、health、モード、実寸法、有効な未完 Kitty の有無を確認し、必要な背景を現在の template と OSC override／host palette から一度だけ解決する。`put` 上限や期限で本文を放したあと、`DcsCommand::Sixel` が終端まで残る場合は routing だけを表す。`Term` 側が空なので後続 `put`・`finish` は何も確定しない。
- `sixel_finish` は保留を取り出し、health と期限を再確認する。下見・描画・PNG 出力は保留の外で完了させ、既存の画像枠に入ったときだけ資産 ID とタイルを作る。既存 right edge、スクロール、文字確定規則を使う。`Term::graphics_deadline` は両方式の最早、`expire_graphics` は各期限に該当した保留だけを放す。同期の状態と期限は `Processor` のまま。
- 実寸法または行列の変更は保留中の Sixel を放す。RIS は保留と2フラグを初期化し、現行ホスト寸法は維持する。`LiveSession::feed` で poison を検出した後、保留を回収する。`finish_input` は既存の健康な同期再生の後で画像を必ず取り消す。`reset`・drop も所有する保留を解放する。別 run の `Term` へ状態を渡さない。

## Context と mutex の順序

`Session::new_with_context_and_role` は `Term` を構築して実セル寸法を設定してから返す。`apply_context` は incoming `QueryContext` の値を使い、`Term::set_sixel_cell_pixels` を **`EventSink::State` の guard が無い状態**で呼ぶ。その後 `Term` の購読フラグを値として読み、guard を取り context と既存の応答を更新して解放する。`advance_input`・`stop_sync`・reset・resize と、`EventListener` に到達し得る `Term` の処理を guard の内側で呼ばない。palette read は `Term` が DCS 開始で必要とする色をコピーするだけで、取得中に `Term` やイベント発送へ戻らない。owner は現行経路どおり PTY resize 成功後に grid と context を同じ制御処理内で適用する。 [現行 owner](../../../crates/server/src/runtime/panes/owner.rs) [現行 EventSink](../../../crates/terminal/src/lib.rs)

## Web の測定と世代

- `TerminalPane::fit` は測った4値と、それを計算した現在 snapshot の `cols,rows` を1組で emit する。通常は `PaneView` が pane/run を添え、専用窓は固定 target を添える。初回および再接続後の有効 snapshot、run 変更、host・描画面の寸法変化、再有効化から fit する。画像の更新だけでは再計測しない。
- 既存 `Client::appGeneration` と ready/active を使って `view` を更新する。切断・選択先変更・run 交代で、古い owner の待機値と成功記憶を捨てる。ready を失った時点で owner を空にする。HTTP に出した job は元の `(connectionEpoch, pane, run, ownerGeneration)` のまま完了を見届け、同じ pane の次の要求には既存の直列制御を使う。旧結果は新世代の成功記憶または待機値を変更しない。
- 現在世代の待機値・送信中値と4値が同じなら追加送信しない。新しい希望値が送信中値へ戻った場合は異なる旧待機値を外す。送信済み HTTP の値は変えず、待機値を最新の希望値へ置き換える。両方が無いときだけ成功済み4値による抑止を適用し、`snapshotGrid` が希望行列と異なるときは抑止を外す。成功記憶は HTTP 成功時だけ更新し、現在世代の失敗時は破棄する。既存の失敗通知と次の自然な計測で再試行できる。 [現行 resize queue](../../../web/src/resize.ts) [既存 wire](../../../web/src/client.ts)

## tasks への申し送り

1. **画像 core**。VTE の routing、Term の保留・寿命と純粋デコーダー、共有 PNG まで。実セル寸法と palette の API を先に定め、core 試験は明示した実寸法相当の値を使う。
2. **実 metric**。core の API を受け、Session／LiveSession と実端末の geometry、Web の4値・世代・負対照をつなぐ。T1 と同じファイルに触れる場合はインターフェース確定後に適用する。
3. **実結合**。前2つを使うローカル／SSH／専用窓の実 CLI に、所有・画像・文字・既存入力の観測と利用手順をまとめる。既存実 PTY fixture と画素・commit 観測を使い、期待色は入力の既知色と Chafa の量子化から定める。Cargo 実行は全ソースと試験の凍結および主担当の静的確認後に、一人が既存 release target で一括して行う。
