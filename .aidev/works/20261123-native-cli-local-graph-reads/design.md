# 設計 · 通常CLIのローカルグラフと履歴

## 操作と認証

- AC1。既存の `sodactl` のmainから `graph show [--json] --url URL [--ca-file ABS]` を扱う。 `Server::connect` と `ws_client::Socket` により現行の `SODA_SESSION` で通常管理WSを一つ開く。 `GraphLinksGet` を読み、次に `GraphRead` を同じソケットで読む。失敗をまたぐ再接続や再試行をせず、両方を検証してから出力する。先に受け取った線は、後で読んだ構成の現在の端末UUIDに両端がある場合だけ含める。 [既存の通常管理API](research.md#a2-現在のrust-apiと資格)
- AC2。 `graph history [LINE] [--limit N] [--json] --url URL [--ca-file ABS]` を扱う。完全な非nil UUIDは直接送る。部分IDは4〜35文字、UUIDの正準形の先頭に当たるASCIIの16進数とハイフンとし、現在の設定から単一の完全IDに解決する。候補なし・複数候補は区別する。 `GraphHistory` に選択したUUIDと明示された1〜6400の上限を渡す。省略はサーバーの既定を使う。出力を作る前に、各行のUUID、明示したIDとの一致、行数と時刻順、種別ごとの項目、本文を検査する。完全IDと指定なしの履歴は現在の設定を改めて取りに行かない。存在しない完全IDへの空の履歴も成功として扱う。[固定CLIの解決方法](research.md#a1-固定typescript)

## 受信と出力

- AC3。リクエストと応答は `management-client::Method` で上限を設定する。受信バイトは既存の `STATE_BYTES` と一致させ、JSONの解析は既存の深さ・ノード上限の中で行う。構成全体、線のUUIDと規則、履歴の行を現行の形で検査する。重複UUID・範囲外・余計な項目を見つけたら既存の `NetworkError` にする。3つのMethodはいずれも通常の一回の読取り。
- showの表は全体状態と改訂、ワークスペース・タブ・ペインの現在の状態、線の種類・元ID・先ID・有効／停止・上限を表示する。historyの表は時刻・線ID・結果・理由・本文を表示する。時刻は現行APIのUTCミリ秒を `at_ms` と明示して出す。線と端末の短いIDを表に使えるが、JSONは完全IDと現在の値をすべて保持する。表の本文はUnicodeで80文字までにし、名前・本文では一行の引用を使い、制御文字と方向制御文字を生で出さない。空の履歴には `(no runs)`。JSONの最上位はshowが `{revision,paused,workspaces,links}`、historyが `{runs}`。失敗時は標準出力を空にし、既存のJSONエラーを標準エラーに出す。引数と資格情報の形式不正は `InputError` で終了2、サーバーに拒否された認証は `AuthenticationError` で終了3。接続と不正応答は `NetworkError` で終了1となり、後者は応答が不正と分かる理由を付ける。見つからない部分IDは `GraphLinkNotFound`、複数候補は `GraphLinkAmbiguous` で終了1。[出力と現在CLIの根拠](research.md#a2-現在のrust-apiと資格)

## 検証

- AC4。固定の実sodaとsodactl、隔離PTYを用いる。実配送とサーバーの現在履歴の同一性を、通常認証・CLIの表とJSON・完全ID・部分ID・上限で確認する。停止した実端末と構成、削除した線、ログアウトの拒否を通常経路で確認する。設定と構成の間の切断・片端欠落、共通の接頭辞、不正な履歴は限定応答を返す隔離WSで検証する。
