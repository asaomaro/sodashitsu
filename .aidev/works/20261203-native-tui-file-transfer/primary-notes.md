# Root一次照合

固定TS HEAD176b20258b2082fa92b70abebc07e08e3023caef、変更しない。`docs/tui-parity.md:159` W31は任意ファイルのリンク/ドロップを外側端末へ委ね、ブラウザーだけがサーバー越しの転送を扱う。`同:97` H44と`packages/tui/src/image/ImagePaster.ts`は画像clipboardと画像用begin/chunk/commitの実装で、任意ファイルの転送UIではない。rootがTuiApp/全tui/srcのupload/file転送導線を検索して照合した。TSに同じ任意ファイルの端末内転送があるとは断定しない。

Rustの固定台帳T9.03.file-transferはremaining、Web転送は`.aidev/works/20261128-native-web-file-transfer/`でlocal/SSH受入済み。`crates/protocol/src/dropped_file.rs`の256MiB/名前/保存pathとremote型、`crates/server/src/runtime/http/dropped_file.rs`のPOST/実接続grant/run検査が現在の入口。`crates/tui/src/connection/clipboard.rs`はHTTP画像全量POSTと有界replyであり、大きな任意ファイルへ全量Vecをコピーする案は使わない。`crates/tui/src/input.rs:713`以降のprefix一覧にfはなく、グラフa/fork Fと衝突しない。既存TUIは任意ファイルclient/画面を持たず、clipboard/機器選択/共通入力の実装をresearchで照合して再利用する。

現行一次照合の追加はresearchへ追記する。稼働state・元repo・実アカウントを操作しない。


Root追加直読: `machines/control.rs:127` の実capabilityはDROPPED_FILE_UPLOAD_CAPABILITY=`dropped-file-upload-v1`。`machines/proxy/websocket.rs::websocket_input_bytes`は広告がある場合だけfile chunk360KiBを受理する。`ws/dropped_file.rs::Screen::accept`はTerminalClient actor必須で、通常local WSへ流用できない。`dropped_files/ingress.rs::admit_remote`は現在actor/session/connection、workspace/pane/runをbindし`conversation_scope(bound,Some(actor))`でscope取得。`panes/work_binding.rs::publish_run`はconnection.publish_with_attachmentとrun lockを実効果時に保持する。

現行Vue `web/src/client.ts::droppedFileOwner/inputDroppedFile`は現在connection/epoch/activepane/painted/run/bindingを捕捉し、一転送と共通最大32入力を保持する。`remoteFile`は同じsocketの専用単調ID、最大4in-flight、112chunks/s、beginACK前もknownUUIDcancel、commit欠落はunknownとし、`dropped-file.ts::droppedFilePaste`は単引用内部escapeと末尾空白、現在modeの8192byte以内で一度貼る。任意ファイル用の既存sourceとしてこれを直接参照する。
