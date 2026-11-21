# 仕様 · 受け取った会話の標準履歴登録

## 概要

利用者が開始時に保持した受領IDと送信元のマニフェストで、今の接続先と設定済みPJにある完成アーカイブを開く。元のセッションを検証し、エンジンが読める名前と現在の作業先にした一件を作成する。既存の記録、先に完成したPJアーカイブと既存のrunはそのまま保つ。

## 設計方針

固定TypeScript版のエンジン別用意、重複探索、作業先の書換えをRustの現行ファイル・接続のプリミティブに結ぶ。入力をファイル名として直接使わず、型付き識別子、Bの既存設定と日時から生成する。確定したアーカイブは読み取り専用で開き、書換えの出力だけを作成専用で登録する。アーカイブ、履歴登録、再開には各々の明確な操作境界を持つ。

## 対象範囲

- 受領済み会話の参照・登録要求、型、通常と選択BのWS経路、登録結果に含む再開用の引数。
- エンジン別のセッション記録の書換え、重複検出、現在PJの確認、非上書きの作成、結果観測。
- 案内付きの配列は利用者または下流CLIが自分でエンジンを起動するために使う。操舵室で管理するPTYの起動には、登録と独立した既存の `agent_resume` を呼ぶ。送受と登録をまとめるCLIは後続。

## 依拠する既存の事実

- 固定版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/work/SessionTransfer.ts:148–203,230–245` が、ClaudeとCodexへの登録、固定argv、5秒・10万件の重複探索、アーカイブを利用する代替を実装している。両エンジン・cwd・同時・旧日時・アーカイブは `SessionTransfer.test.ts:17–19,33–52,90–94,117–122` で確認できる。
- `crates/agent-usage/src/source.rs::Sources` が環境で選んだClaudeの候補ルートとCodexのsessionsルートを保持する。同 `source/history.rs::{catalogue,resume_record}` は、現在の一覧と再開が選ぶファイルを型にしている。件数と期限でpartialを返す。重複不在の判断には、それと区別した検索の完了が必要。
- `crates/agent-usage/src/source/export.rs::{scan,Transcript,verify_transfer}` がエンジンID・JSONL・UTF-8と原文SHA-256を検証する。 `persist/src/file.rs::BoundedFile` は通常ファイルと一貫した窓の読み取りを扱う。
- `runtime/work_transfer/archive.rs` と `crates/protocol/src/agent_transfer.rs::{Manifest,archive_directory}` で受領IDと相対パス、許される記録のサイズを決める。 `runtime/work_binding/transaction.rs::Project`、 `work_binding/memory/directory.rs::Area` が現在設定と実ディレクトリーの証明を持つ。 `runtime/work_transfer.rs::wait_io` は公開受付を持つ操作と、切断後の物理資源を保持する。
- `crates/persist/src/atomic.rs::PreparedWrite` の一時ファイルとCreateOnly、 `atomic/directory.rs::PreparedDirectory` のガード内受付と実配置、 `file/directory.rs::ParentDir::names` の件数と時間を再利用できる。 `Cargo.lock` の jiff 0.2.45 とローカルソースの `Timestamp::{now,strftime}` にロケール非依存のUTC時刻がある。
- `runtime/panes/tests/agent_resume_ws.rs` には既存の履歴を実PTYで再開するfixtureがある。 `scripts/smoke_agent_import.py` には、同じA/B構成で正しいアーカイブを作り、選択中Bの物理Peerを公開前に止めるfixtureがある。

## インターフェース / データ構造

- `work_import_install` を通常認証または選択中SSH TerminalClient WSで呼ぶ。引数は `workspace_id`、 `expected_folder`、 `receipt_id`、 `meta`。 `receipt_id` は受領開始応答、 `meta` は書き出し開始メタデータの現行 `Manifest` である。同じPJと相対アーカイブを参照する。WS本文は16KiB以内。待機は30秒。
- 正常応答は `{directory,status,native_path,resume_argv}`。新規登録の場合は `status:"installed"`、実履歴のパスと型付き引数配列を返す。既存の会話がある場合は `status:"existing"`、上限・アクセス条件で不在や公開を確認できなかった場合は `status:"unavailable"`。後二者の `native_path` と `resume_argv` はnull。 `directory` は元ペインと受領IDを含むPJからの相対パスで、入力の確認に成功していたアーカイブを指す。
- 指示は案内ファイルの位置と現在PJを含む。Claudeは `["claude","--resume",id,prompt]`、Codexは `["codex","resume",id,"-C",project,prompt]`。実行用の一行文字列は出さない。

## 振る舞いの詳細

1. 共有転送枠に一件の登録を加える。接続有効性、Bのアタッチ、設定版を保持する。サーバー内の標準履歴登録をエンジンを越えて一件に直列化し、競合要求は `capacity` として処理開始前に返す。失効・応答取消後も物理作業まで両方の枠を保持する。
2. 現在の指定PJと相対アーカイブを固定し、元ペイン配下で一致する受領ディレクトリーと案内ファイル、 `transcript.jsonl` を確認する。設定PJは全階層でリンクを辿らず、親要素はそこまで確認したディレクトリーFDから辿る。受領内の所有者・私有モード・通常ファイルを検査する。申告したサイズ、会話の種類とID、UTF-8の完結JSONL、原文SHA-256を再検証する。準備した内容にはこの実記録のバイトを用いる。
3. Claudeは設定された `CLAUDE_CONFIG_DIR` の `projects`、設定がなければ現在のサービスユーザーの `~/.claude/projects` をターゲットにする。重複探索は有効な設定・既定の両ルートを対象にする。PJ名は `CLAUDE_CODE_PROJECT_DIR_NAME` の安全な一要素か、現在PJをUTF-16のコード単位にし、ASCIIのA–Z、a–z、0–9だけを残して他を一単位ずつハイフンに置く。たとえば `/tmp/work space` は `-tmp-work-space`、`/tmp/作業 🙂` は `-tmp------`。上書き設定は文字コードがUTF-8の単一要素で、絶対名、スラッシュ・バックスラッシュ、制御文字、 `.`、 `..` を拒否する。空の上書きは既定の生成規則を使う。生成名・上書き名は最大200バイトで、不正な上書きや超過の場合はアーカイブを指す `unavailable` を返す。明示したルートに相対パスなどの不正値があれば、既定ルートへの履歴登録を行わず `unavailable` を返す。名前は `<id>.jsonl`。各行の文字列 `cwd` を現在PJに置き換える。
4. Codexは現在の `CODEX_HOME`、設定されていない場合は `~/.codex` を使う。重複探索は `sessions` と `archived_sessions`。1回取得したUTC時刻から `sessions/YYYY/MM/DD/rollout-YYYY-MM-DDTHH-MM-SS-<id>.jsonl` を組む。 `session_meta`、 `turn_context` のオブジェクト `payload` に現在PJを `cwd` として設定する。その他の情報は保持する。変換済みの先頭行は、標準履歴の一覧と再開が使う64KiBの読取り枠内とし、既存の先頭行検査に通らなければ受領先を示す `unavailable` にする。
5. 固定版と同じく履歴の名前を大小文字を畳んで確認する。Claudeの深さは1、Codexは3。探索一回に5秒・10万件を共有上限として使い、各ディレクトリーの同一性と列挙中の変更を確認する。不在を返す直前に、事前に調べた全ディレクトリーと見つからなかったルートを再度開いて証拠を照合する。更新時刻の粒度内で名前が変わる場合もあるため、再確認時は各ディレクトリーを当初の件数上限で再列挙し、名前とエントリー型の組も比較する。初回と再列挙で5秒の上限を共有し、経路と名前の証拠に8MiBの予算を使う。上限に達した場合の結果は不確定にする。ルートが存在しない場合は対象位置を検査して不在を確認する。リンク、I/O、変更、打切り、未対応の型で不在を確証できなければ未登録とする。同じIDの名前が既にあれば既存扱いとする。
6. 取得した記録は最大64KiB窓とまたがる行で処理し、一度に全レコードのJSON配列を保持しない。cwdを書き換えたJSONLは64MiB以内にする。元のデータを読んだFDとサイズ・同一性を再検査し、物理履歴ルートを確保して作成専用の一時ファイルへ用意する。共有排他のまま公開直前に探索・アーカイブ・物理PJの確認をやり直す。書換え済みの準備ファイルは公開受付より前にファイルFDで同期する。
7. 現行接続と設定版の短い同期ガードで公開を受け付け、実OSファイルの配置は外で行う。置換済みの既存名には書かない。受付直後・実配置直前にもPJ・元記録と履歴ルートから公開先の親まで、準備名と実FDの物理同一性を検査する。実配置後は公開先の親と初期化した祖先を同期し、完了を確認した後に `installed` を返す。配置が成立すれば、要求取消、応答喪失、同期失敗で巻き戻さない。完了確認では、現在Bの既存履歴検索を会話IDとPJで照合する。

## ドメイン固有の考慮

- 同じサーバープロセスに対する同時登録を直列化する。別プロセスの同じOSユーザーのエンジンによる後発の更新まではロックできない。登録直前の再走査とCreateOnlyで復旧し、名前が他の内容へ変わった場合は上書きしない。
- 登録処理が元の受領アーカイブや既存runを起動したり変更したりしない。実際のエンジンとのやり取りは、作業先と所属を検査する既存の再開操作へ渡す。

## エラー処理 / 異常系

存在しないアーカイブ、種類・会話ID・原文サイズ・ハッシュの違い、アーカイブ内のリンク、選択・PJ変更は要求を拒否する。履歴探索でリンクを見つけて不在の確証がない場合、その他の不確定探索と同様に `unavailable` と現行アーカイブを案内する。既存IDは `existing` で案内する。完了受付後の結果が不明か、配置済みで同期が不明かは既存の `transfer_result_unknown` と `transfer_sync_unknown` で区別する。自動で再登録を行わない。

## 受け入れ基準との対応

- AC1: 固定版 `SessionTransfer.test.ts:17–19,33–52` と現行の受領試験の「task」「remote task」を登録する。両種類の使うファイル、作業先、内容・保持した非cwdフィールド、元のアーカイブの原文と既存一覧を実際に照合する。
- AC2: 同 `:33–52` の固定引数を材料に、サーバーが返す案内付き配列だけを解釈し、エンジン別の要素数と境界、案内の絶対パスと現在PJを確認する。登録直後のrun一覧が同じであることも確認する。`runtime/panes/tests/agent_resume_ws.rs` の既存PTY fixtureに空白入りのPJで別操作の再開を行い、現在PJと会話IDが実argvに届くことを確認する。
- AC3: 固定版 `SessionTransfer.test.ts:90–94,117–122` と `assertAbsent` を元に、既定と設定済みClaude、過去のCodexとアーカイブ、リンク、打切り、別PJで同時登録、最終名衝突を個別に作る。アーカイブのリンクと履歴探索のリンクで異なる応答を確かめる。空白・非ASCIIを含む生成名と200バイトの受理・201バイトの `unavailable`、不正な上書きを検証する。実履歴全体の新規件数と先行のバイト列、未登録時の受領アーカイブを確認する。受付後に履歴ルートや公開先の親を差し替える負例も独立に止め、旧・新のいずれに履歴が出ないことを確かめる。配置後に同期だけ失敗する試験では `transfer_sync_unknown` と残る履歴一件を別に観測する。別のIDとdigestの負例は同・現行の受領記録を不一致にして持ち込む。
- AC4: 現行 `scripts/smoke_agent_import.py` のA/Bと実OpenSSH・計測Bを再利用する。正常系ではBだけに履歴を置く。Bがファイルの準備を終えた公開受付直前で物理Peerを切るケース、同時点でPJを変更するケース、公開に成功した後に応答を止めるケースを分ける。各受領ファイルと現在Bの履歴を再選択後に数える。
