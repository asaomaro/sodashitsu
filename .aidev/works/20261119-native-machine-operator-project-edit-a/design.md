# 設計案 — 操作元Aの実行内CLIから編集する

- コマンドは `sodactl work file read --edit --path PATH`、`sodactl work file write --path PATH --document-id ID --version HASH < FILE`、`sodactl work file status --path PATH --document-id ID`。通常ファイルの読取り・一覧・検索はそれぞれ既存の受付を利用する。
- Aの実行内NDJSONは各ヘッダの操作名で経路を選ぶ。追加行の共通は `version:1` と `path`、保存には `document_id`、`file_version`、`text`、状態には `document_id`。固定相対pathは1024バイト、完全なUUIDと現行Hash、本文は512KiB。Bの編集を実行中のrunが同じ場合だけ追加本文を読む。保存の追加行と編集読取りの応答だけ、最大エスケープ＋包絡と改行を収める。既存の他操作の上限を広げない。
- Aの専用ソケットは通常のペイン起動確認、実runのcapability、ローカルのカーネルUID、元のログインと専用SSHの固定世代を照合する。予定されたrunの起動が確定するまで待つ。読み取り・一覧・検索と共通の処理枠を取得し、同期のsend gateを通した物理書き込みが終結するまでreleaseしない。
- Bへの要求は専用の `project_edit::Request` の三種だけ。Aの元依頼に保存されているworkspace_id、request_id、run_idと引受を入力に追加する。Bの結果とAのCLI結果に同じ相対位置、版、文書IDがあることを検査する。普通の汎用接続には編集を追加しない。
- 保存結果のCLIは `queued` 等の受付状態を表示する。Bの `saved` と書き込んだ版を確認するには同じ文書のstatusを使う。Aから送信前の拒否、Bが返した拒否、送信後に結果が分からない状態を区別する。AからBへ再送せず、Bのold receiptは引き続き資格と本文が同じ場合だけ照会できる。確定前にソケットが閉じれば outcome_unknown を返す。
- Aの進行可能時間は既存の8秒を基本とする。Aのペイン内受付と本文送信は2秒、B側の本文受信は2秒。ネットワーク上の個別チャネルは既存の8秒上限で管理される。B側物理保存は受付とは別の所有で終結する。
- 実CLIでは、Aに同名の別ファイルを置き、Bだけの64KiB既定読取り、512KiB編集、更新、古い版の拒否と結果照会を確認する。PTYの停止・切断前後に設定されたA・Bの拒否と物理効果を照合する。

## 操作名と結果

| ソケットの操作 | 本文の欄（プロトコル版に加える） | 正常応答 |
| --- | --- | --- |
| `operator_project_edit_read` | `path` | 指定位置、本文、版、編集票。書けないファイルの票はnull |
| `operator_project_edit_save` | `path`、`document_id`、`file_version`、`text` | 同じ位置と票のWriteStatus。保存済みの版は送った本文のSHA-256 |
| `operator_project_edit_status` | `path`、`document_id` | 同じ位置と票のWriteStatus |

既定の読み取りは引き続き64 KiBで本文と位置を返す。明示した編集読み取りだけが512 KiBと版・票を扱う。保存の入力は空も受け付け、改行とCRLFを変換しない。ソケットは先頭の認証行に既存予算を適用し、追加行を受け付ける前に同じcapabilityの現行runを確認する。編集readの応答とsaveの要求にのみ512 KiBの6倍エスケープから算出した予算を使用する。saveとstatusの結果は既存の閉じた状態値のまま扱う。

## 受付と確認できる効果

AのRelay自身が送信済み判定に使うのは、OpenSSHチャネル上の最初の物理DATAを送ったかどうか。書き込み前に拒否した場合はその拒否を返す。Bが明示した受付拒否を返した場合はその拒否を伝える。書き込みが始まった後に結果を確認できない場合は `outcome_unknown` とする。現行runでなくなり結果の送信が許されない場合、CLIは保存行を送った事実から結果不明として扱う。同じ票と現行の資格がある間はstatusで状態を見られる。CLIが保存のローカル受け付けを確認できない場合も、入力全体が届いた可能性がある段階では保存を再送しない。

## 受け入れ

- AC1 実行が確定した同じ担当にのみ、Bの編集読み取り・保存・状態を結線する。通常のread/list/searchと別ペインの拒否を確認する。
- AC2 通常の本文、空、上限、CRLF・UTF-8の保持と、別の版・ID・位置・余分/重複欄の拒否を確認する。
- AC3 保持ログイン・実runと2枠で送信と退役を管理する。実ソケットとOpenSSHの既存経路に専用ルートを追加する。
- AC4 未送信の拒否、明示拒否、送信済みの結果不明、受付、状態、確定版を独立に試験する。
- AC5 実OpenSSH、Rust/Node.js SDKが発行した依頼、実PTYと配布用CLI、同名のA/Bファイルで動作を照合する。

Aのクライアントが保存行を渡した後に閉じても、一件を引き受けたRelayは実チャネルの終結を所有する。担当run・保持ログインの失効、サービス停止、物理期限は既存の送信ゲートを閉じる。処理枠は応答を待つソケットの所有から独立している。

保存では物理送信の期限をソケット全体の期限より500 ms手前に置く。開設を待っている間の失効や期限では、Relayが未送信と確定して返す。開設の処理自体は回収まで保持し、その後も保存本文を送らない。ソケットは全体の期限より100 ms手前まで判定を待ち、残りを結果の送信に使う。CLIが保存行を書き始めた後に正しい応答を受け取れなかった場合は結果不明と表示する。

## 依拠する既存の事実

- 通常readの64 KiB、行上限、8秒は現行プロトコルに定義されている。 [通常読取りのプロトコル](../../../crates/protocol/src/pane_invocation/project_read.rs)
- Aのペインソケットの2秒とローカルピア認証、同じ担当への許可は既存の受付にある。固定PJ用の二件枠と試行期限は同じAccessが持つ。 [ペインソケットの受付](../../../crates/server/src/runtime/pane_invocation.rs) [起動照合](../../../crates/server/src/runtime/panes/hub.rs) [固定プロジェクトの処理枠](../../../crates/server/src/runtime/operator_requests/project_read.rs)
- AのRelayには保持ログイン、runの送信ゲート、既定8秒、物理チャンネルのDATA開始の判定がある。 [リレーの送信と回収](../../../crates/server/src/runtime/machines/proxy.rs)
- Bの編集専用経路は512 KiBの本文と三操作、本文受信2秒、実書き込みの別所有を持つ。 [Bの受け入れ済み仕様](../20261119-native-machine-operator-project-edit-b/design.md)
- 再利用する既存経路の詳細は調査記録を参照する。 [実装の調査](research.md)
