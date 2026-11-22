# 設計 · WebプレビューヘルパーのブラウザーPC確認

## 発行と消費

`crates/protocol/src/web_preview` に公開locatorと利用者の証明を表す。locatorは非ゼロの正規UUIDの `id`、`http://p<32桁の小文字16進数>.localhost:<port>` の `origin`、`origin + /probe` の `url` だけ。現行表示の `offers::Endpoint` と同じループバックOrigin判定を共有する。証明は同じIDと、パディング無しURL-safe Base64で正規に符号化した32バイトの `secret` だけを読む。43文字に限定し、非正規の末尾ビット・パディング・追加キーを拒否する。ログに文字列を出さない。[調査 R1・R2](research.md)

`crates/preview-helper` の新しい証明待受は、操作管理WSのUUID、機器経路（ローカル、または現在のscope UUIDと物理接続UUID）、表示許可のUUID、既存 `valid_parent` を通した親Originを受ける。操作元が現在の資格と所有を調べて渡す値で、今回は固定の試験呼出し元を使う。ひとつのインスタンスで証明ID、Host用16バイト、32バイトのsecret、スクリプトのnonceをそれぞれ乱数から作る。暗号乱数に失敗したときは発行しない。入力の証明JSONを保管しない。時刻は最初の発行予約からの単調時計で、期限は30秒以内。期限の等号以降は失効する。[調査 R1・R2](research.md)

消費時に同じ接続・機器・表示・親Originと、今回のIDの証明を渡す。secretは形式を検査した後、復号した固定長32バイトを `subtle::ConstantTimeEq` で照合する。共有ロック内で時刻と全入力を確認し、成功した一回だけ有効状態を閉じ、停止を通知する。誤入力が先に届いても現在の有効な証明を消費しない。既に消費済み・停止済み・期限切れの場合には成功しない。ロックの所有中にブラウザーの応答全体を待つことはしない。

## ループバック上の配信

IPv4 `127.0.0.1:0` の実TCPにだけbindする。物理peerもIPv4ループバックに一致させる。HTTP/1のorigin-form `GET /probe` と、一件の完全一致のHostだけに確認画面を返す。上流転送が置く通常の `127.0.0.1:<port>` Host、別Host、複数Host、別URI、クエリ、GET以外は本文なしで拒否する。locatorのOriginとHostは、発行時に生成した16バイトと実待受ポートから組み立てる。受信側の親Originは、発行元から受けた別の入力を検証した値であり、CSPと `postMessage` の宛先に使う。 ChromiumはIPv6リテラルを `frame-ancestors` のHostソースとして扱わないため、Bindingを作る前に拒否する。設定済みのホスト名・IPv4の対応は同じ構文とOriginの照合を使う。[調査 R1](research.md#r1--固定typescriptのブラウザーpc確認)

確認画面はno-store、no-referrer、nosniff。html内のスクリプトはランダムなnonceに限定し、CSPは `default-src 'none'`、元の親だけの `frame-ancestors`、`base-uri 'none'`、`form-action 'none'` を含む。 `parent.postMessage` の第2引数は検査済みの完全一致の親Origin。メッセージ本体は `soda-preview-helper-probe`、同じID、secret。別Originの親には埋込み拒否で本文のスクリプトが走らず、正しいsource・Origin・IDを持つメッセージも受からない。正しい親ではChromeの元のネットワーク許可と同じOriginに限るiframe属性を使う。[調査 R1](research.md#r1--固定typescriptのブラウザーpc確認)

接続を受けた時点で上限16のセマフォを一枠消費し、17件目は読み取らず閉じる。Hyperの一件のHTTP処理に8KiBの入力バッファと5秒のヘッダー期限を指定し、物理読取りから要求行・ヘッダー終端を含めて最大8KiBまで渡す。keep-aliveを無効にし、接続は5秒の全体上限を持つ。期限・消費・停止でstateが閉じた後の物理書込みは、一回のpollに限定した同じ状態ロックと期限検査で拒否する。そこまでに送出した本文の残りを、次の証明として再利用させない。closeは最初にstateを無効にして待受を閉じ、関連ソケットとタスクを終了してから戻る。Dropも同じ停止を通知する。[調査 R2](research.md#r2--rustの再利用箇所)

## 検証

- AC1。配布外の試験fixtureの標準出力にlocatorだけを出し、異なるOriginの親2つから実Chromeで確認画面を開く。許可した親はiframeのwindow・Origin・IDと合うメッセージを受け、別親には一致するメッセージが0件。secretの照合は標準入力に渡し、その値は出力しない。実TCPでは誤Host、重複Host、通常上流Host、クエリ、別パス・メソッド、absolute URIを送り、証明本文が0件。現行の配布手動ヘルパーも起動する。
- AC2。元の接続・機器・表示と、1フィールドずつ別の現行接続・別機器・別表示先・別親Originにした入力、過去の接続、異なるID・secretを用意する。表示先または親Originだけを替える試行ではIDとsecretを正しい値のまま使い、拒否されても元の証明は残る。間違った入力を拒否した後、二つの正しい入力を同時に渡して成功が1件、以後すべて0件。発行から30秒の直前と等号を別々の待受で測り、等号に達した側は成功0件。部分ヘッダーで16接続を占有し、17件目を拒否、終了した枠に新しい接続を受ける。終端を含め8192バイトの正しいGETを許可し、8193バイトの要求では本文を返さない。実TCPで接続後5秒未満に完成させた要求は成功し、部分要求が5秒の等号まで残れば接続を終了する。
- AC3。実TCPを保持して、明示停止してjoin、所有をDrop、期限到達を個別に起こす。元のTCPへの再接続と部分リクエストの切断を確認する。所有のDropでは試験管理役がDrop前に同じ待受のJoinHandleを取り出し、全接続の終了までjoinする。期限到達も同じ待受タスクの完了を観測する。消費後も同じ回収を確認し、実行した待受や認証を実稼働のSodashitsuに追加しない。
