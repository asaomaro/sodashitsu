# 仕様 · 実 CLI の Sixel を現行端末の画像セルへ表示する

## 概要と設計方針

現在の pane/run の PTY 入力順で Sixel を読み、完全な DCS を既存の PNG 資産・セル・配送で確定する。通常のローカル／選択 SSH 先の Chromium とローカル X11 の固定 run WebKitGTK は同じ画像セルを読む。固定 `decodeSixel` の命令走査と色変換を Rust に移す。保持した本文を2回走査し、寸法と仕事量を検査してから必要な RGBA だけを確保する。Node/WASM の実行時組み込みと新しいデコーダー依存は導入しない。 [要件](requirements.md) [調査](research.md)

## 対象範囲と依拠する既存の事実

- VTE の `ansi.rs::Performer` と `Handler` が既存 DCS ライフサイクルを引き渡す。`lib.rs::{change_state,advance_dcs_passthrough}` は ST と `cancel` 後の `unhook` を区別できる。`$q` は既存 DECRQSS。 [調査 A1](research.md#現行-rust-への接続と影響範囲)
- kernel の `term/sixel_graphics.rs`（新規）、`term/mod.rs`、`term/inline_image.rs`、`term/kitty_graphics.rs` は専用保留、既存 PNG 作成・保持、配置を扱う。現行レンダラーは PNG を配置セルの矩形全体に表示する。既存 `LiveSession` と owner は同期更新と画像の期限を別に待機し、EOF で画像保留を回収する。 [調査 A2–A3](research.md#現行-rust-への接続と影響範囲)
- `crates/terminal/src/{lib,events,live}.rs` と kernel の `event.rs` が既存の実セル寸法と配色を渡す。ブラウザー側は `TerminalPane.vue::fit`／`PaneView.vue`、通常・専用窓の resize 接続と `web/src/resize.ts` を使う。`fit` は現在、行列が同じ場合の pixel 変更を送らない。既存の resize・画像 wire とレンダラーを共用する。 [調査 A4](research.md#現行-rust-への接続と影響範囲)

## DCS の対応範囲

| 項目 | 受け付ける入力と結果 |
| --- | --- |
| 開始・終端 | intermediate なしの DCS `q`。スカラーの `P1;P2;P3` は最大3個で、省略は0。`P1=0`、`P3=0`。ST は既存 DCS の `ESC` `0x5c` または生 `0x9c`。実 Chafa は7ビットの開始・終端を使う。 |
| ラスタ | 本文の先頭に正の `"1;1;Ph;Pv` を1回要求する。1:1 の画素だけを扱い、他の比率・ラスタ省略・途中再指定では画像を採用しない。Ph/Pv は最小の画像域。寸法を超えて実際に立ったビットを含め、末尾の空ビットと最後の `-` は宣言高さより先へ画像を延ばさない。 |
| 本文 | `?`–`~`、正の十進数の `!` 反復、色の `#`、行頭へ戻る `$`、6走査線進む `-`。数字・区切り・反復の欠落や対応外命令を拒否する。左端と帯の移動は検査付き。VTE から渡された本文バイトだけを数え、VTE の DEL の無視は既存どおり。 |
| 色 | index 0–255。初期選択は0。`#i` は選択、`#i;2;r;g;b`／`#i;1;h;l;s` は定義して選択。RGB・明度・彩度は0–100、色相0–360。非ゼロ Sixel の描画には定義済み色が必要。HLS は DEC の青0・赤120・緑240と固定実装の sector 変換を用い、成分を最近傍の8-bit 値にする。画像内だけのパレットで、再定義は後続の描画に効く。 |
| 背景 | `P2=1` は画像域を透明で初期化、`P2=0/2` と省略は DCS 開始時の描画背景を不透明で敷く。SGR template の `INVERSE` なら前景、通常は背景を選ぶ。直接 RGB を使い、名前付き・indexed は現在の OSC override、次に既存 host palette から解決する。背景が必要で解決できない場合は画像を採用しない。本文は立ったビットを重ね描きし、0ビットで同じ画像内の既描画を消さない。以前の別画像と重なるセルは現行の画像置換に従う。 |
| 端末上の位置 | 既定および `CSI ? 80 l`・`CSI ? 8452 l` では現カーソルの列を保ち、配置高−1行を現在の VT スクロール規則で進む。`place_inline_image(..., false)` を使う。`80h`（固定位置）または `8452h`（画像右側のカーソル）が要求されている間は画像を採用しない。個々の `l` で戻り、RIS は既定に戻す。照会や他の Sixel モードは今回の範囲外。 |

`Ph/Pv` は DEC の最小域として扱う。幅は宣言幅と出力された列の末尾の最大、実描画高は宣言高と非ゼロビットの最大行の大きい方とする。たとえば宣言1×1で赤を12行描く調査入力は1×12。宣言17行で最終帯の空ビットだけが18行目以降にある入力は17行。これは固定 TypeScript の宣言高さ clamp から変える点。DECSDM は原典間に記述差があるため、実 Chafa の前置列と対象の XTerm 振る舞いを選んだ範囲を利用手順に書く。 [調査 F1–F5](research.md#判明した事実)

## 保持、デコード、共有予算

- `Performer` の DCS 選択は status／Sixel／その他のいずれか。Sixel の `start`、`put`、`finish`、`cancel` を既存 `Handler` の既定 no-op callback でつなぐ。誤った途中 ESC・CAN/SUB は `cancel` を先に送り、続く `unhook` が画像を確定しない。正常な ST の `unhook` だけが `finish` へ進む。status の16 ASCII バイトと他の文字列の順序を保つ。
- `Term` が1件の Sixel を保持する。VTE が DCS `q` を認識した時から10秒で、入力で延長しない。本文は64 KiBまでで、境界を越えたら保留を直ちに放す。`graphics_deadline` は既存 Kitty と Sixel の最早、同期の期限は独立。正常 ST 経路でも期限を再検査する。画像が無いときは期限や新規待機を作らない。
- 1回目の走査は厳密な構文、色、矩形、仕事量を preflight する。反復を展開する前に `反復数 × 6` を課金し、全体で524,288画素候補まで。1回の本文走査は64 KiB以内。2回目は同じ命令走査で同じ仕事量の枠内を描く。色領域は最大256枠、bitmap と同サイズの別の一時バッファは持たない。
- セル幅・高さが確定した現行実測値から `ceil(画像幅 / cell_w)`、`ceil(画像高 / cell_h)` を計算し、配置全体へ右・下を透明パディングする。画像外側の余白は P2 が不透明でも透明。パディング込みで各辺1,024、64,000画素（RGBA 256,000バイト）、配置1,024セルが上限。全計算を検査してから padded RGBA を1個確保し、本文画像域だけを背景色で初期化する。非整数セルでも既存レンダラーの全セル幅への画像引き伸ばしを避ける。
- Kitty が有効な未完転送を持つ間は新規 Sixel の受付を見送る。先の Kitty 転送を保ち、同じ pane で双方の生画素保持を重ねない。Kitty の終了・取消・期限経過後の新しい Sixel は受付を再開でき、通常の文字処理は続く。PNG の48,000バイト出力制限は Kitty の既存ストリーミングエンコーダーを共用する。資産8、行・セル、表示フレーム1 MiB・取引16 MiBの枠も共有する。枠・符号化・配送で画像を扱えない場合も、既存の文字の確定と入力を続ける。 [調査 A2–A3](research.md#現行-rust-への接続と影響範囲)

## 実測セル寸法と resize 所有

- `Session` は生成時と `apply_context` で `QueryContext.cell_pixels` を kernel の Sixel 用の正のセル寸法へ渡す。既存 `EventSink` の `Palette::color` に相当する同期読み取りを `EventListener` 経由で使い、Term の OSC 色 override と組み合わせる。照会応答や新しいイベントは発行しない。`owner::geometry_context` の現行 `pixel_width/cols` と `pixel_height/rows` を整数の実測値として使用する。
- Sixel の開始時にセル寸法が未知なら画像を保留しない。ブラウザー計測の受付は非同期で、通常の入力が待たされることはない。初回表示前などの画像は、実セル寸法が登録された後の新しい DCS で再試行できる。受理された行列 resize、または実セル寸法の変更・消失は保留中の Sixel を取り消す。同値の再通知は無効化しない。既に確定した PNG は従来どおりセルとともに扱われる。RIS は外部の現行セル条件を保ち、画像保留とモードを初期化する。
- `TerminalPane` は初回の有効 snapshot、run の変更、ホスト／描画面の寸法変更、既存のフォーカス・再有効化で fit を行う。描画面の寸法も監視し、行列が同じでも実 pixel 新値を含む4値を既存経路へ渡す。計測値のない隠れた画面やブロック中には送らない。画像結果の通常 snapshot 更新だけで fit を再起動しない。
- `ResizeScheduler` は現在の接続／pane／run の世代に成功済みの4値を覚え、同一の待機／送信中／成功値を抑止する。最後の希望値が送信中の値と異なる場合、過去の成功値と同じでも最新値として保持する。現行 snapshot の行列が希望値と異なる場合は、以前の成功による抑止を避ける。送信は既存の同一 pane 直列と最新値への集約を保つ。失敗時は当該成功記憶を無効にし、既存の失敗通知と次の計測イベントから再試行する。専用の自動 retry loop は作らない。接続切替・再接続・ペイン/run 交代で旧世代の見届けと記憶を分け、旧 HTTP 結果を現在世代へ採用しない。 [調査 A4](research.md#現行-rust-への接続と影響範囲)

## 異常系と確認方法

- malformed、資源超過、未対応モード、未知寸法、打切り・期限では画像を確定せず、保持していた資源を放す。DCS の残りは通常の ST／取消／次の ESC の境界まで読み飛ばす。EOF・poison・reset・drop では保留を回収する。部分 PNG、端末セル、カーソル、PTY 応答へ拒否結果を出さない。成功時にだけ画像セルを確定する。
- 実 CLI fixture と全試験ソースをそろえ、候補を凍結して主担当が静的確認した後に一人の Cargo 担当が通常構成を実行する。既存 release target を共有し、`--release --locked` を使用する。ローカル／実 SSH の Chromium、ローカル X11 の実 WebKitGTK と既存 vendor/端末/画像の局所回帰を検証し、作業外の固定コミットで起動を確認する。境界修正の負対照は該当する製品条件を隔離して戻し、生ログと復元を記録する。 [リポジトリ規約](../../../AGENTS.md) [回帰規約](../../conventions/regression-negative-control.md)

## 受け入れ基準との対応

- AC1: 調査 F3 の実 Chafa（前後の文字、異なる既知色 PNG、`-f sixels --stretch -s 4x2`）を各実 PTY へ出し、3表示先でセル位置・元色の量子化後の画素・前後の文字を観測する。実 PTY から既存の `CSI 16 t` 応答でセル寸法の登録を観測してから CLI を実行する。ST 前と後は同じ PTY の分割出力で比較する。
- AC2: 同じ CLI 運転を使い、現行セルの消去・上書き、履歴と再購読、文字選択・フォーカス、同じ run に入力したキーの結果を観測する。操作の元は既存 Chromium／専用窓の端末操作 fixture。 [Kitty 受け入れ](../20261128-native-kitty-cli-images/test-result.md)
- AC3: 現行の実 OpenSSH の選択先 fixture、別 pane/run、固定 run 専用窓で別色・別文字を出力して比較する。物理再接続と run 交代を経由し、その時点の選択対象で旧画像を観測しない。 [既存の所有経路の実試験](../20261128-native-web-remote-inline-png/test-result.md)
- AC4: DEC 構文・調査 A1/A3 と上記の数値から、分割 ST・CAN/SUB・不正 ESC・EOF・期限、描画高／寸法・反復・入力・PNG・保持・配送枠、未知／変更 metric の手製境界を作る。各拒否の後に文字、キー、正常 Sixel を確認し、同期の期限は画像と別に観測する。
- AC5: `./scripts/smoke --terminal-vendor`、既存端末の UTF-8/VT・OSC 1337・Kitty、resize の試験を入力とし、配布候補・外部 worktree 起動と別コンテキストの最終レビューを記録する。`docs/web.md` と `docs/terminal-core.md` に実 CLI の使い方・対応範囲・資源上限と実機範囲を記載する。 [既存の vendor 入口](../20261128-native-terminal-vendor-tests/test-result.md)

## architecture の要否

VTE の完了／取消、副作用のない下見と画像確定、`QueryContext` と kernel の境界、Web の同寸法測定と owner の世代が関わる。責務と失効順序を architecture で明示してから、core、実 metric、実結合のまとまりを tasks に落とす。
