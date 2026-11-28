# 構造設計 · 独立 TUI の端末内画像

## アーキテクチャ概要

既存の `Projection` が画像を含む同一の取引を確定する。単一・分割の viewer は本文の可視行を使って描画計画を作る。外側 `Terminal` が実際に書いた画像の所有を管理し、viewer が全書き込みの成功を確認して ACK を返す。形式・上限・操作の仕様は既決の設計を使う。 [設計](design.md) [判断 D3・D4](decisions.md) [調査の実装アンカー](research.md#実装アンカー)

```mermaid
flowchart LR
    S[既存の端末投影 WS] --> P[Projection と Snapshot]
    P --> V[単一・タブの Viewer]
    V --> G[本文の可視範囲と画像計画]
    G --> V
    V --> T[Terminal が TTY へ出力]
    T -->|全書き込み完了| V
    V -->|既存 ACK| S
```

## コンポーネント / モジュール

| 編集分界 | ファイル | 責務 |
| --- | --- | --- |
| T1 | `crates/tui/src/{lib.rs,projection.rs,screen.rs,graphics.rs}`、必要な `graphics/` の子モジュール、投影・画像の単体試験、`crates/tui/Cargo.toml`、`Cargo.lock` | 受信画像の検査、共有予算、PNG 画素の正規化、同じ本文座標での全体表示と印、Kitty／Sixel の出力列。ファイルや TTY に触れない。 |
| T2 | `crates/tui/src/{tty.rs,input.rs,connection.rs,connection/tab.rs,view.rs,view/tab.rs}`、各既存配下と結線の単体試験 | 検出と同じ FD 上の応答、接続単位の購読、対象の選択、論理描画を既存の書き込み・ACK に接続し、外側の所有を片付ける。 |
| T3 | `scripts/smoke`、隔離実端末 fixture、`docs/tui.md` | 固定バイナリを通常入口で動かし、実画面・実 PTY・復元を観測する。利用条件と上限を利用者に示す。 |

`graphics` と、`Projection`／`Snapshot`／`screen`／接続への画像用追加部分には Linux の cfg を付ける。`png` の直接依存も Linux 対象。非 Linux の既存公開文字 API は同じ型名・入口で利用でき、任意 `graphics` は従来の `IgnoredAny` として読む。Linux の公開 `Projection::new` と `Endpoint::{parse,local}` も既定は画像無効。 [設計の対象範囲](design.md#対象範囲)

## インターフェース / データモデル

型名と責務を T1 と T2 の境界とする。Rust 内部の crate 限定 API を使う。

| API | 入出力と所有 |
| --- | --- |
| `Projection::with_graphics(target, Arc<GraphicsBudget>)`、`Snapshot::graphics()` | 既存 `Target` に固定した投影を作る。確定した `Snapshot` は任意の `GraphicsSnapshot` を所有する。画像構造が不正であれば `None`、メタデータ予算で拒否した場合はペイン見出し用の印フラグだけ返す。 |
| `GraphicsBudget::new()`、各 `Charge` | viewer 起動時に一つ作り、単一・タブの全投影と購読の置換に同じ `Arc` を渡す。圧縮 8 MiB とメタデータ 16 MiB は別の残量。予約の成否と解放を予算が管理し、予約を持つデータが解放される際に `Charge` を落とす。 |
| `screen::VisibleBody`、`screen::visible_body(snapshot, area)` | `Snapshot` と既存 `viewport` の実際に描く行キー範囲を借用し、本文列数・外側原点・カーソル座標を持つ。`area` は単一・分割の見出しを除いた本文矩形。既存 `paint` と `pane_body` はこの計算を使い、画像付きの内部入口は同じ範囲と本文の印を受け取る。 |
| `graphics::plan(mode, bodies, free_kitty_ids) -> GraphicsPlan` | `GraphicsMode` は `Text`／`Kitty`／`Sixel`。`Sixel` には利用できる実セル寸法と実外側行列の値を渡す。`bodies` は描画対象の `Target` を対応付けた `VisibleBody`。返り値は `Target` ごとの本文内の印と見出し印、今回の Kitty ID と Sixel の有無、位置指定込みの画像列。内部の一時復号は一枚ずつ。描画計画は `Snapshot` を借用し続けない。 |
| `Endpoint::with_inline_images(enabled) -> Endpoint` | `run_target` 専用のコピーを作る。Linux の `Endpoint::open` と、`Endpoint::open_tab` が初期化する `TabConnection` はフラグを各 `pane_subscribe` の条件に使う。接続の意味は `Target` と既存の照合で決まる。 |
| `Terminal::image_mode()`、`Terminal::free_kitty_ids()`、`Terminal::has_sixel()` | 現在の描画プロファイルとサイズ世代、自由な ID、既存 Sixel 描画の有無を返す。候補 ID は利用中・書き込み中・能力確認用を除いた代替画面内の正の値。候補提示時点では TTY の所有を作らない。 |
| `Terminal::begin_frame(scope, image_ids, paints_sixel)`、`finish_frame(token)`、`abort_frame(token)` | `scope` は `Pane(Target)`／`Screen`。旧画像を対象指定で消す、または専有した Sixel 面をクリアするための先頭列と、フレームの token を `begin_frame` が返す。書き込みの予定に入った時点で旧・新 ID または Sixel 面を回収候補に保持する。`finish_frame` は全書き込みの成功後に現在の所有へ反映し、`abort_frame` は回収候補を残す。 |

### 画像の寿命

1. 画像部分の読み取りは `Commit` の任意 `RawValue` を借用する。既存の文字 `Pending` が取引の所有、行キー、行幅、sequence、ワイヤ予算を先に確認する。正常な文字に対してだけ画像を構築し、同じ `current` の差し替えで公開する。画像は差分行共有の対象から外し、欠落時にも古い配置を参照しない。 [設計の commit 規則](design.md#画像を含む-commit-の確定と予算)
2. 行・スパン・資産表の容量に対する `Charge` は毎回組み立てた `GraphicsSnapshot` が持つ。入力 Base64 を上限内で厳密にデコードし、同じ購読・`Target` の旧 `current` に同じ資産 ID があり、デコードした元 PNG バイト列とセル寸法が完全一致する場合だけ、検査済みの `Arc<ChargedPng>` を共有する。この場合は PNG の復号・画素正規化・再エンコードを省ける。ワイヤと新しい行・スパンの検証は毎回行う。別の購読や `Target`、元バイト列・寸法が異なる入力には通常の画像検査を適用し、不正・欠落時は旧資産を引き継がない。
3. `ChargedPng` は比較用の元の圧縮バイト `source: Box<[u8]>`、描画用の正規化 PNG `normalized: Box<[u8]>` と `Charge` を所有する。両方の実バイト数を合算して全体の圧縮 8 MiB から予約する。構築中も旧 `current` の費用は続く。同一の `Arc` を旧・新 snapshot が共有する期間は同じ確保を一度だけ数え、最後の参照を落とした時点で解放する。予約失敗時は既定の印に移る。ワイヤの借用値と一枚分の一時バッファは処理終了時に捨てる。
4. PNG の再利用元は同じ投影の旧 `current` に限る。描画計画は上限内の独立した出力列を持ち、外側の Kitty ID 表も PNG・RGBA を所有しない。タブの別ペインでは各 `Projection` の ACK 済み `current` を描画に借りる。Sixel 出力は既存の計画単位の処理上限で抑える。出力列や購読をまたぐ資産キャッシュは追加しない。

## 処理フロー / シーケンス

### 能力確認、接続とサイズの更新

- `Terminal` の初回プローブ候補は `SODA_TUI_IMAGES` と `TERM` で決める。未設定・`auto` では Kitty の候補だけ、`sixel` では条件に合う Xterm の候補だけを照会する。候補なし・無効・中間層の経路は画像向け問い合わせを送らず `Text` とする。 [利用者設定](design.md#インターフェース--データ構造)
- `run_target` が `Terminal::enter` と能力確認を終えてから `Endpoint` の画像フラグを確定する。そのコピーを、単一の初回・方向選択・旧 run 復帰・切断後の同 run、分割の初回・タブ切替・ワークスペース・配置再接続・切断復帰へ渡す。タブの一時解約後は `TabConnection` の同じフラグで再購読する。初回から文字プロファイルの経路では画像フラグを送らない。 [設計の能力確認](design.md#能力確認と最初の購読)
- 同じ FD の読み手は一時点に一つとする。起動時は既存 `enter` から画像プローブまで連続して起動処理が読み、その後は既存 `keyboard` からの入力分岐を通る。Sixel 再照会は稼働中ループに応答待ちを登録し、通常の TTY 読みと並行する別の read を作らない。既存 `Decoder` の CSI／文字列フレーミングに応答の分類を足し、閲覧専用も同じフレーミングを通してから終了キーを判定する。遅延・分割レポートは終了用 prefix、通常キー、ペーストを構成するバイトから除く。
- `SIGWINCH` を読んだ時点でサイズ世代を進め、応答待ちには照会世代と正の行列を保存する。応答と同時に resize が読めるときは resize を先に処理する。A→B→A でも旧応答の世代は一致しない。古い一件は消費してから次を送る。照会期限を超えたら Sixel の描画をこの viewer の終了まで停止し、届いた遅い応答は捨てる。起動時に決めた購読は維持し、確定した最新画像を以降の描画に利用するかは現在の外側プロファイルで判断する。

### 描画と ACK

- 画像有効の viewer は `Terminal` に一つ作る共有 `Arc<GraphicsBudget>` を受け取る。単一 viewer の初回・置換投影と、タブ viewer の初回・置換・再購読の各投影生成で同じ Arc を `Projection::with_graphics` へ渡す。無効の接続は画像を購読せず文字表示を続ける。投影生成の共通経路で共有予算を渡しても、新たな画像資産の取得は行わない。`Endpoint` の真偽値だけで画像予算を新規作成しない。
- 通常描画も、新しい Sixel を描く場合または `Terminal::has_sixel()` が真の場合は `Screen` を選び、旧面の消去と現在表示してよい全ペインの文字・印・画像を一つのフレームで再描画する。これには resize 再計測中や timeout の文字・印への退避も含む。再計測成功は現在の描画済み snapshot から ACK を増やさないローカル再描画を要求し、内側 PTY の次の出力を待たない。

1. 単一は既存の `Controls`、タブは既存の `Viewer::present` が描画を開始する。初回 confirm を必要とする場合は先に完了させる。タブのペインごとに既存の `painted` に代わる ACK 済み sequence を記録する。Sixel の全体描画では、今回の `Stamp` と一致するペインだけ確定済み・未 ACK の `current` を使い、ほかは ACK 済み sequence と現在値が一致するペインのみ使う。ローカル再描画は ACK 済みのペインだけを使う。
2. viewer は一フレームにつき一つの期限と、対象 `Stamp`、現在の接続・タブ選択・描画サイズ世代を保持する。タブは既存 `SEND_TIME` と初回購読期限の早い方、単一は `Terminal::write` の既存期限と復帰の期限の早い方を、分割された書き込みを含む描画全体で使う。先頭の消去、各本文と印、画像、カーソルを直列に書く。既存の `Controls::wait` とタブの `guard`／`write` を拡張し、各出力片の前後と最後の ACK の直前で期限・停止・resize・接続失効を確認する。保留したソケット通知は既存の有界キューを使い、容量超過や失効時はフレームを破棄する。
3. 全片が実際に書け、既存の対象照合と世代が有効なら `finish_frame`、その後で既存 ACK を送り、最後に ACK 済み sequence と入力可能状態を更新する。ローカル再描画は `finish_frame` まで。途中でサイズだけが変わり、元 `Stamp` と接続がまだ有効なら、後片付け後に新しい可視範囲で同じ `Stamp` を描き直せる。Sixel 実寸の応答がまだなければ文字と印で再描画する。元の期限内に完了しなければ ACK を送らず既存の描画失敗になる。

### 書き込み途中の所有と後片付け

| 状態 | 外側 `Terminal` が持つ状態と動き |
| --- | --- |
| 計画のみ | 既存の所有だけが有効。破棄しても新しい消去列は不要。 |
| 書き込み直前から全片の完了まで | 現在のフレーム token と、消去中の旧 ID・作成しうる新 ID または Sixel 面を保持。ペイン更新時は変更しない他ペインの所有を保つ。成功または中断が確定するまで次のフレームを始めない。 |
| 全片の書き込み完了 | `finish_frame` が消去済み ID を捨て、今回新しく描いたものを所有する。フレームが失効して ACK を抑止する場合はその所有も後片付け対象にする。 |
| 途中失敗・取消 | `abort_frame` が後片付け前の状態を残す。次の正常描画または外側復元の前に CAN／ST で中断列を閉じ、関連 ID の対象消去または専有 Sixel 面の消去を送る。後片付けが失敗すれば新規フレームを開始せず既存の復元へ進む。 |

TTY は各画面の表示対象を判断しない。viewer がペイン置換・overlay・再接続中へ遷移するとき `Screen` を明示する。購読を停止する overlay は確定した新購読から再描画し、ワークスペース選択の復帰は有界キューを追いつかせたうえで ACK 済みの既存画面を使う。正常終了・信号・I/O エラーの最後は `Terminal::restore` が回収候補を含む必要な消去を画面復帰列より前に送る。既存 250 ms と `Drop` の最善努力を使い、termios は出力失敗時にも復元を試みる。 [設計の所有規則](design.md#描画と-tty-の所有)

明示 Sixel の回収対象は TUI が専有する代替画面内の描画。検証した Xterm 390 が通常・代替画面で共有する画像保持枠は端末が管理する。既定の Xterm は文字表示とし、明示 Sixel の反復描画による呼び出し元画像の消失は端末側の制限として扱う。 [判断 D12](decisions.md#d12--xterm390-の-sixel-は既定で有効にせず制約を明示して選ぶ)

## 設計判断

- 画像の変換は純粋な計画に留め、資産の所有は `Snapshot`、外側の表示 ID と実書き込みは `Terminal`、画面選択と ACK は既存 viewer に置く。これで外側の消去のために内側の画像や古い投影を保持する必要がなくなる。
- `Terminal` の既存 FD を共有参照で使う経路を維持する。所有台帳の短い更新には同期的な排他を使い、TTY I/O や画像変換の間はロックを保持しない。描画中のネットワークとキー処理は既存の待ち合わせを使う。
- 既存の本文範囲・トランザクション・表示切替を拡張する。外側プロトコルの追加を一般化するイベント層や切り抜き合成は、今回の二形式・既存 UI に不要。

## tasks への申し送り

- T1 で共有 API と画像予算・表示計画を実装し、commit、PNG、可視範囲と予算を単体検証する。同じ資産の完全一致で共有されること、同 ID でもバイト・寸法・購読対象が変われば共有しないこと、共有中は一度だけ課金して最後の参照で解放することを確認する。T2 は確定 API で既存の入出力と遷移を結線し、起動時の候補選択、遅延応答、フレーム中断、ACK 抑止と復元を結線側で検証する。T3 は通常入口に実端末・実 PTY のシナリオを結線し、既定 Kitty、明示 Xterm Sixel、既定 Xterm の文字表示で、それぞれ画素・通常キー・終了後の復元を観測する。 [AC 対応と入力](design.md#受け入れ基準との対応)
- 工程で共有 API を先に確定し、各検証を始める前に対象となる製品・テストソースを凍結する。Cargo の実行担当は一人とし、同じ既存 release target と `--locked` を使う。必要な実製品検証は固定バイナリを使い、別 worktree の起動確認と独立最終レビューへ進む。 [リポジトリ規約](../../../AGENTS.md)
