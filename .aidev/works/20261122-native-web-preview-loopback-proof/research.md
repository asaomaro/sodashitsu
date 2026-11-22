# 調査 · WebプレビューヘルパーのブラウザーPC確認

## 調べたこと

- TypeScriptが操作元とブラウザーが同じPCにあることを、どの接続とブラウザーの制約で確認するか。
- 期限、接続上限、一度だけの証明をどの処理が担うかと、Rustにある同等の境界を再利用できる場所。
- 実ブラウザーと実ソケットによる確認を、配布しない試験用入口から実行する方法。

## R1 · 固定TypeScriptのブラウザーPC確認

`176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/preview/LocalPreviewProbe.ts:9–52` は、IPv4の `127.0.0.1` にだけbindし、16バイト分の乱数を使った `p<32 hex>.localhost:<port>` と `/probe`、GET、物理peerの一致を要求する。上流転送はHostを `127.0.0.1` にするため、通常のアプリ転送で証明画面の本文は得られない。本文は32バイト乱数由来のsecretとUUIDを含み、許可した親へだけ `postMessage` する。CSPはnonce付きのスクリプトと同じ親Originだけの `frame-ancestors`。HTTPはno-store、no-referrer、nosniff。locatorの型はID、Origin、URLだけ。ヘッダー8KiB、接続16件、ヘッダーと要求のタイムアウト各5秒。停止時に保持したソケットを切断し、待受を閉じる。

同 `packages/server/src/preview/ManagedPreviewHelpers.ts:20–74` は発行から30秒の期限を付け、元操作接続とviewerで予約し、同じ機器経路と証明ID・secretを照合する。消費した同じ証明は次の開始に使えないよう、非同期処理の前に表から取り除く。接続別2件・全体32件という予約枠は、今回の部品を起動する後続の管理側にある。TypeScriptのsecret比較は同じ長さを確認した後の `timingSafeEqual`。

同 `packages/web/src/preview/helperProbe.ts:4–31` はlocatorのOrigin、URL、UUIDを検証して隠しiframeを開く。ブラウザーのローカルネットワーク許可はiframe属性で該当Originに限定する。iframeのwindow、受信event Origin、メッセージ種別、ID、secretの形式を照合する。失敗と取消では25秒以内にタイマー、イベントリスナー、iframeを処分する。親Originが異なる場合はサーバーからのHTTP成功自体と、ブラウザーで埋込みやメッセージ取得が拒否されることは別の観測となる。`packages/protocol/src/preview.ts:13–25` が証明の43文字のbase64urlと構造を定義する。

## R2 · Rustの再利用箇所

- `crates/protocol/src/web_preview/offers.rs::Endpoint::new` は現行のループバックOriginの接頭辞、32桁小文字16進数、数字のポート、不正なauthorityを検証する。`crates/preview-helper/src/gateway/access.rs::{valid_parent,random_value}` に管理Originの検証とgetrandomによる乱数がある。
- `crates/preview-helper/src/gateway.rs::{serve,GuardedSocket}` はIPv4待受、有限セマフォ、HyperのHTTP/1入力制限、物理書込みごとの期限と権限検査、taskが接続を回収してからの終了を担当する。独立した短い証明にも同じ順序を使える。現行Gatewayはアプリ・HTTP/WSの転送を公開するため、証明の公開面を作る根拠にはせず、共通する入力型や守りを再利用する。
- `crates/server/src/runtime/transport.rs::{accept,accepted,connection}` が実TCP対向アドレスを取得できる箇所で、通常HTTPのHostと同一Originは `runtime/http/preview_origin.rs`。実同一マシンへの直接起動は後続の管理側で物理接続と併せて判断する。

## R3 · 検証の起点

`scripts/smoke_web_preview_gateway.py::chromium` は隔離ブラウザーを実行する。既存fixtureとブラウザー制御で許可された一時ローカルOriginのiframeを開く部分を確認済み。証明自身は、同じPCから発行した許可された親、異なるローカルOriginの親、誤ったHostや要求の生TCPを使う。配布サーバーに試験目的の証明発行APIを足さず、テスト用のプロセスが公開locatorを出し、証明照合は標準入力で行う。

## 設計への申し送り

実行中の操作元、機器経路、viewerの確認そのものは管理受付からの入力とする。証明の待受は同じ組で期限内に消費できる能力を持ち、消費と停止について物理終了までの寿命を閉じる。通常のアプリ上流からのHostと同じ入力では本文に達しないことを動作で確認する。
