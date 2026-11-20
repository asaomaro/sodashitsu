# 設計 — 担当MCPから固定Bの作業メモを残す

## 入出力

`remote_work` の `operation:"memory"` と次の `action` を使う。MCPの成功結果は表のJSONオブジェクトを既存の結果 envelope に載せる。

| action | 追加引数 | 成功結果 |
| --- | --- | --- |
| `list` | なし | `{"entries":[NAME,...]}` |
| `read` | `name` | `{"name":NAME,"text":TEXT,"content_version":VERSION}` |
| `write` | `name`、`content`、既存メモの更新時のみ `version` | `{"name":NAME,"content_version":VERSION}` |

NAMEは既存の128 ASCIIバイトの単一ファイル名、TEXTとcontentは0～256 KiBのUTF-8文字列、VERSIONとversionはSHA-256の小文字16進64桁。作成時のMCP引数にはversionを省略する。明示的なnullや他の操作の引数は拒否する。listは最大200件の厳密な昇順で返す。readはBの本文と計算した版を返す。write成功の版は提出本文から計算する。同一版でも本文が既に一致するなら成功を返せる。変更が必要な並行更新は版と配置を直列化する。

Bへの内向きJSONには `workspace_id`、`request_id`、`run_id`、`operation_id` とBのクレームを含める。Aが現在の担当資格と操作ごとに発行したIDから組み立てる。Bの返信では同じ四つのID、action、read/writeなら選んだnameを確認する。readはtextとcontent_versionを照合し、write成功のcontent_versionは提出本文から計算して照合する。明示的なnullを使うのは内向きwriteの `expected_version` が新規作成の場合だけ。ユーザーにクレームと内向きの資格を返さない。

## Bの対象・保存と認可

Bの既存 `ProjectAccess` で依頼クレーム、担当run、現在の相手と固定ルートを解決する。Bの依頼に保持した `Target.binding.pane` と確定したプロジェクトを使い、`.soda/agent-memory/<pane UUID>/` のメモへアクセスする。呼出元の指定で保存場所を変える入力は受け付けない。同じ元ペインの認可済み担当は同じ物理メモ領域を共有する。

通常バインドの処理を、固定ディレクトリのファイル操作とバインド資格の検査に分ける。両方がファイル操作を使う。ルートから私用ディレクトリをpinして、所有者・パーミッション・ファイル種別・ハードリンク数・上限を確認する。読み取りの前後に同じファイルの実体とメモ領域の鎖を照合する。保存はステージから同じディレクトリへアトミックに配置する。メモ入口の対象範囲は、既存ShellのOS権限に影響しない。

既存の `LockLease` を共通の保存処理で私用ステージのペイン別ターゲットに取り、版と200件の確認、配置と読戻しを直列化する。初めてメモ領域を作る前に認可を確認する。保存用ファイルを作った後、現在の内容と版、領域の鎖、ロックの保有を検査し、最後にBの現在の依頼資格をcommit gateで照合する。このgateで許可される前に失効した場合は本文の配置を止める。許可後は既存のatomic処理で効果を確定し、呼出側が切断しても物理I/Oが終わるまで枠とロックを保持する。レコードのロック中にファイルシステムを待たない。配置直前にも、認可後の通常renameの前にメモ名の実体、本文の版、種別を検査する。操舵室を通る更新は同じロックで順序付ける。外部からの直接変更は最後に観測した時点までを検査し、OSのrenameはリンク先をたどらない。外部のプロセスと条件付きで同じパスを置き換える操作はOSのrenameにない。B用の読み取りは既存2秒の物理I/O、書き込みは最大5秒。異なる担当プロジェクト操作と既存の二枠を共有する。

## 失敗の公開と入力上限

MCPの操作エラーは元のJSON-RPC IDに、既存のツールエラーの形式と `ProjectMemoryError` のコードを返す。拒否の例は `conflict`（版・実体が異なる）、`not_found`（メモがない）、`resource_limit`（本文または件数）、`invalid_request`（リンクなど扱えない対象）、`unavailable`（IO）とする。Bが効果なしを確かめた書き込みのエラーは、相関ID・操作・名前の一致する拒否として返せる。Bで効果が進行したか確かめられない場合や、送信後に相関する応答を失った場合は `outcome_unknown`。自動再送をせず、現在の同じ担当から本文・版を読み直せる。Aの接続開始や送信前認可でアプリケーションの書き込み要求を送っていないと分かる場合は、その拒否の理由を保持する。部分送信や確認喪失を未送信とみなさない。

Aで認可を失った公開前の読み取りは本文を外して `stale_pane`。未確認の書き込みは公開前なら `outcome_unknown`。途中まで公開したフレームは役割を問わず追記せず閉じる。MCPは中途のUnix応答で本文なしの不完全応答エラー、未確認の書き込みは `outcome_unknown` を元のRPC IDに返す。Bの本文やクレームはエラーに含めない。

list/readの内部要求は16 KiB、writeの要求と全応答は2 MiB。AのUnix NDJSONは本文上限と別に終端LFを一つ使う。BのHTTP JSONはLFなしで本文上限内。最大本文256 KiBを1バイトごとにエスケープしても上限内に収まる。大きいMCP入力は、受付を完了した正規のtool callで相関可能なIDとmemory/writeの形がある場合に限る。実ディスパッチでは厳密な型を検証する。既存edit/saveと非書き込みや空白行・EOFの128 KiB制限を維持する。

## 受け入れ基準との対応

- AC1は通常のread/write/listと空本文、字句・型、256 KiBを全エスケープする本文の効力、1バイト超過の拒否と既存本文不変。
- AC2はBの元ペイン、Bの別ペイン、Aのルートと実cwdに同じ名前で異なる本文を置き、Rust・Node.js両SDKの実担当から固定対象、同じ元ペインの共有、通常ペインと指定のすり替え拒否を確認する。
- AC3は元の本文とも互いとも異なる二つの本文を同じ版から競合させて一回の更新と敗者のエラー、版を省略した同名の並行作成で一回の作成と敗者のエラー、領域のリンク・物理差し替えで両方の保存先が未変更、送信前の失敗と本文・版不変を各々観測する。Bが確定した後にAで応答を失い、回線と認可を維持した別要求でBの本文・版と確定回数が一回であることを確かめる。別試験でAの公開前と部分書き込み後に保持ログインを失わせ、元RPC IDと本文を追加しないことを観測する。
- AC4は実OpenSSHの回線を切断し、同じ初期化済みMCP子が元IDの拒否だけ返すことを確認する。通常バインドHTTPの版付き保存、最大本文と認可の回帰を含む。

## 依拠する既存の事実

- 現行の通常メモ型にはファイル名・本文・版とHTTPの上限がある。通常バインドの実ファイル処理は所有者、リンクと私用ディレクトリを検査する。 [型](../../../crates/protocol/src/work_memory.rs) [保存](../../../crates/server/src/runtime/work_binding/memory.rs)
- `LockLease` は同じ物理親と対象の排他・所有者・待機期限を扱う。既存の `PreparedWrite` と物理I/Oの `Outcome` を使い、書込みはcommit gateと実際の効果を区別できる。 [ロック](../../../crates/persist/src/lock.rs) [配置](../../../crates/persist/src/atomic.rs) [効果](../../../crates/persist/src/operation.rs)
- Bの依頼元ペインはTargetにある。現在の固定先の認可と物理確認は既存の編集・スキル取得で使っている。Aは保持ログイン、回線とrunを実公開ごとに確かめる。 [Bの対象](../../../crates/server/src/runtime/tasks/targets.rs) [Bの固定アクセス](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [AのUnix公開](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [Relay](../../../crates/server/src/runtime/machines/proxy/operator.rs) [MCPの応答](../../../crates/sodactl/src/work_mcp.rs)
