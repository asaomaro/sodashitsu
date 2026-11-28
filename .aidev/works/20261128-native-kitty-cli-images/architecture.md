# 構造設計 · Kitty画像の処理と所有

## 構成と責務

画像を出力したpane/runのPTY所有者が、ローカル・SSHに共通して端末モデルを管理する。購読者はそのrunの確定済み表示を受け取る。 [仕様](design.md)

```mermaid
flowchart LR
  PTY[現在runの実PTY] --> Owner[PTY owner]
  Owner --> Live[LiveSession]
  Live --> Parser[VTE Parser / ANSI Performer]
  Parser -->|Kitty APCの開始・本文・完了・取消| Term[Termの画像転送]
  Term -->|完成PNG| Cells[既存画像資産とセル]
  Term -. 画像の次の期限 .-> Live
  Live -. ownerの既存待機へ .-> Owner
  Cells --> Projection[既存PNG投影と端末WS購読]
  Projection --> Workspace[通常Web ローカル・SSH]
  Projection --> Agent[固定run専用窓]
  Workspace --> View[共用TerminalPane・TerminalImages]
  Agent --> View
```

| 境界 | 主なインターフェースと所有 |
| --- | --- |
| VTE | `Perform` とANSI `Handler` に既定no-opの `kitty_apc_start`、`kitty_apc_put`、`kitty_apc_end`、`kitty_apc_abort` を置き、`Performer` が中継する。`Parser` が先頭G・本文・ST待ちの字句状態を所有する。バッファや時計を持たないので `no_std` の既存利用者も処理を継続できる。根拠は `third_party/vte/src/lib.rs::{advance_esc,change_state,PendingString}` と `ansi.rs::Processor`。 |
| Term | `KittyGraphics` が現在の `KittyApc` と未完 `KittyTransfer` をそれぞれ任意に保持する。`KittyApc` はヘッダー・本文とその開始期限、`KittyTransfer` は宣言寸法・受理命令数・開始期限・有界RGBAを持つ。STで命令を解釈し、完全な画像だけを既存 `InlineImages` へ入れて置く。`Term::{graphics_deadline,expire_graphics,cancel_graphics}` はこの保留だけを管理する。根拠は `term/{mod,inline_image}.rs` の既存セル配置・資産の入口。 |
| LiveSessionとPTY owner | `LiveSession::{graphics_deadline,expire_graphics}` がTermへ委譲する。`owner.rs` は現行待機配列へ画像期限を加え、起床時に回収する。`feed` 前と最終STでも期限を照合する。`next_deadline`・`flush_expired` は既存の同期描画専用で、画像の取消で入力や観測の準備判定、描画変更を更新しない。根拠は `crates/terminal/src/live.rs` と `crates/server/src/runtime/panes/owner.rs` の同期・待機・EOF。 |
| 投影とWeb | `RenderSnapshot::graphics` と `ws.rs::finish_display` が既存行キー・PNG資産を現在購読へ渡す。専用窓は `AgentTerminalWindow.vue` の現在の `Client` に画像オプトインを足す。通常Webを含め共用描画のscope/run検査とBlob解放を利用する。 |

## 処理と状態の遷移

1. **字句と取消。** VTEはAPCの最初のGだけを画像として開始する。SOS、PM、非G APCは既存の無視経路へ進める。開いたGの中でESCを見たら次のバイトまでSTの判定を保留する。`0x5c` なら完了、それ以外は画像中止を通知して、同じバイトをESCの続きとして処理する。CAN/SUBは既存のVTと同じ順で `execute` へ進める。ANSI `Performer::execute` はCAN/SUBを画像取消へも渡し、SUBの既存 `substitute` とCANの既存動作を維持する。これでGフレーム内と、フレーム間にTermの転送だけが残る場合の両方を取り消せる。無関係な文字やOSCは既存VTだけで解釈する。
2. **二つの期限と置換。** 同じParserがGを認識してTermへ通知した時刻から、開いたフレームの10秒を数える。同期のrawバッファから初めて再生されるGは、この通知時に画像保留を作る。それ以前は既存同期バッファの予算で所有し、別のlexerや受信時刻の移送は加えない。既に開始済みの画像期限は同期の保持・再生で延長しない。未完転送がある場合は、受理済みの開始の期限と開いたフレームの期限の早い方で回収する。新開始か継続かはSTで判定する。期限前の有効な新開始がSTに達したら旧保留を捨て、新開始フレームのG時点から10秒で新転送を所有する。旧期限をまたいだフレームはその途中でフレーム・旧転送を解放し、STまでの残余を捨てるため新開始としても受け取らない。次に始まった有効なGフレームから回復する。期限と同時のSTは期限切れ。形式や上限を満たさない画像命令も保留を解放し、後続文字と次の有効な画像を受けられる。
3. **解放と終端。** 期限やoverflowで`KittyApc`・`KittyTransfer`の確保領域を手放す。VTEの字句状態はST/CAN/SUB/別ESCまで従来順で進め、残余を文字へ戻さない。resetは `Term::reset_state` にて保留を取り消し、既存grid初期化を行う。EOFではownerがpoisonの有無にかかわらず `finish_input` を呼ぶ。healthyなら同期保留を先に反映し、その結果にかかわらず未完のAPC/転送を解放してから結果を返す。既知のpoisonによるエラーの扱いを維持し、`FinalPane` に未完の確保領域を移さない。完成済みセルは既存表示の所有に従い、WS切断や再購読はPTYの途中転送を取り消さない。

## 設計判断とtasksへの申し送り

- VTEを一度通す構成で通常文字・同期更新との処理順を保つ。Termが期限と画像資源を一緒に所有し、サーバーは待機時刻の設定とEOFの呼び出しを担当する。これにより画像表示のための新しいI/O経路、PTY応答、VTE内部の時刻依存を増やさずに済む。
- 作業は、① VTEからTerm・LiveSession・ownerまでの受理と回収、② 既存投影の確認と固定run窓オプトイン、③ 実Chafa・配布Web/OpenSSH/WebKitの結合検証と文書にまとめる。①②は既存画像wireで独立に実装・点検できる。③は両者が揃った候補で行う。①で境界・再同期・EOF・画像期限と同期readyの分離を点検し、②で通常/専用窓の購読とrunの所有を点検する。利用単位の分割はしない。
