# 設計 — 操作元の担当から接続先の本文を読む

## 依拠する既存の事実

- 実行内の呼び出しでは現在のpane/runと起動時のcapabilityをUNIXソケットの1024バイトの受付行で照合する。質問の追加内容は専用の有界通信に分かれている。 [調査](research.md) [呼び出し契約](../../../crates/protocol/src/pane_invocation.rs) [サーバー受付](../../../crates/server/src/runtime/pane_invocation.rs)
- Aの起動結果が現在のrunと操作元の通常ログイン、物理Pin、Bの元依頼と引受を持つ。Bの専用経路はリンクに結び付くActor、元アプリ、10分の依頼期限、物理PJを確認する。 [Aの起動と報告](../20261119-native-machine-operator-result/design.md) [Bの現行照合](../../../crates/server/src/runtime/tasks/operator/machine.rs)
- `workspace_files::read_scoped_bounded` は期待する物理PJの安定ハンドルとinodeを検査し、同じFDから指定位置を有界に読む。通常ブリッジのファイル操作は元の起動依頼を自動で採用しない。 [読み取り部品](../../../crates/workspace-files/src/fs.rs) [既存のブリッジ入口](../../../crates/server/src/runtime/bridge/dispatch.rs)

## Aで許可する実行とローカル入口

Aが実PTYを取り付けて起動を確定した現行runへ、元の通常ログイン、物理Pin、Bの依頼と引受、確定したrunを登録する。状態は実行中の登録だけに持つ。待機フックとは独立し、起動時に選ばれたClaude CodeとCodexで利用できる。Aの登録は最大32件、最長10分。停止、同一runの終了、ログアウト、物理接続の失効で使えなくなり、Bの依頼期限でも早く終わることがある。

実行内のRust CLI `sodactl work file read --path <相対位置>` は同じ既存のソケットで、本文閲覧の操作名と現在のpane/run/capabilityを固定形の受付行で送る。AのHubが予約済みか取り付け済みの同じrunとcapabilityを照合する。取り付けとBの起動確定までは、そのrunの受付だけに待機を許し、結果が出るかrunが終了したら待機を終える。CLIは受付の応答を受けてから、相対位置の小さい文書を続けて送る。相対位置はUTF-8で最大1024バイト、ローカルの追加要求行は最大4KiB。Aは起動済みの登録を現行の所有者のもとで選び、今回の読取りIDを発行する。期限内に物理接続とログインの同じ許可を再確認して問い合わせる。読み取り用の処理は全2件、全体は最大8秒。大きな結果は上限内でJSONを一件返す。CLIから引受値、通常ログイン、Bの絶対パスを指定する欄は設けない。

## Bで読む物理プロジェクトと結果

Aからは既存の専用Operatorのチャネル種別に、操作名、Bのworkspaceと依頼ID、確定run、引受、読取りIDと相対位置を送る。BのHTTP本文は最大4KiB。汎用ブリッジにはこの操作を登録しない。Bは現在のActor、引受、起動済みrun、元アプリ、期限と物理PJを検証する。保存していた元の物理実体を既存の同一FDの読み取りへ渡し、呼び出しの時点で新たに別のプロジェクトを選ばない。

BのファイルI/Oは既存の最大2件の枠を利用する。読取りと公開前の物理照合には同じ2秒の期限を適用し、テキスト本文はUTF-8で64KiBまで。読取りID、元の依頼とrun、要求した相対位置、本文だけを閉じた応答にする。経路の最大応答は416KiBで、エスケープした最大本文も扱える。物理PJと元アプリ・Actorを結果の公開直前にも照合し、失効した本文は返さない。Aは応答の読取りID、依頼、run、相対位置と、元のローカル実行・通常ログイン・物理Pinを再確認して、CLIへ相対位置と本文のJSONを返す。Aのrun停止とSSHの物理書き込みを同じゲートで順序付け、停止後に未送信の要求は送らない。結果は診断や常設の履歴に保存しない。

## 検証

- AC1 は起動済みの正しいAの実行、別ペインと別run、未起動、停止、ログインと回線の拒否で確認する。
- AC2 はBの元Actor、引受、runと元アプリ、物理PJの差し替えと途中変更を確認する。
- AC3 は通常のテキスト、相対パスの境界、拒否するキーと操作、上限と期限を確認する。
- AC4 はRust CLIから実PTYの受付、専用チャネルと汎用ブリッジ・通常HTTPの分離を確認する。
- AC5 は実OpenSSHでA/Bの本文を異なる値にして、同じAの担当から正しいBの結果を受け、失効時に本文を受け取れないことを観測する。

## 通信文書

Aのローカル受付はNDJSONで `{"version":1,"operation":"operator_project_read","pane_id":"…","run_id":"…","capability":"…"}`。現行時は `{"version":1,"result":{"pane_id":"…","run_id":"…","status":"running"}}` を返す。続く要求は `{"version":1,"path":"src/lib.rs"}`、成功は `{"version":1,"result":{"path":"src/lib.rs","text":"…"}}`。失敗は既存の `{"version":1,"error":{"code":"…"}}` の固定コードを使う。CLIの標準出力は成功時の `{"path":"src/lib.rs","text":"…"}` 一件。

B専用の要求は `{"action":"read_project_file","workspace_id":"…","request_id":"…","run_id":"…","claim":"…","read_id":"…","path":"src/lib.rs"}`。Bの成功応答は `{"action":"read_project_file","workspace_id":"…","request_id":"…","run_id":"…","read_id":"…","path":"src/lib.rs","text":"…"}`。識別子は現行契約の非ゼロUUID、引受は既存の64桁の小文字16進数を使う。宣言したキーはすべて必須で、重複と余分なキー、型違いは拒否する。
