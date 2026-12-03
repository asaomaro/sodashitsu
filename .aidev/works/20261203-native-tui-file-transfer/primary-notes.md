# Root一次照合

固定TS HEAD176b20258b2082fa92b70abebc07e08e3023caef、変更しない。`docs/tui-parity.md:159` W31は任意ファイルのリンク/ドロップを外側端末へ委ね、ブラウザーだけがサーバー越しの転送を扱う。`同:97` H44と`packages/tui/src/image/ImagePaster.ts`は画像clipboardと画像用begin/chunk/commitの実装で、任意ファイルの転送UIではない。rootがTuiApp/全tui/srcのupload/file転送導線を検索して照合した。TSに同じ任意ファイルの端末内転送があるとは断定しない。

Rustの固定台帳T9.03.file-transferはremaining、Web転送は`.aidev/works/20261128-native-web-file-transfer/`でlocal/SSH受入済み。`crates/protocol/src/dropped_file.rs`の256MiB/名前/保存pathとremote型、`crates/server/src/runtime/http/dropped_file.rs`のPOST/実接続grant/run検査が現在の入口。`crates/tui/src/connection/clipboard.rs`はHTTP画像全量POSTと有界replyであり、大きな任意ファイルへ全量Vecをコピーする案は使わない。`crates/tui/src/input.rs:713`以降のprefix一覧にfはなく、グラフa/fork Fと衝突しない。既存TUIは任意ファイルclient/画面を持たず、clipboard/機器選択/共通入力の実装をresearchで照合して再利用する。

現行一次照合の追加はresearchへ追記する。稼働state・元repo・実アカウントを操作しない。
