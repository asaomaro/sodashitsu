# 仕様 · 会話の引き継ぎCLI

## 概要

現行の `sodactl work handoff` から、通常の接続先Aの現在会話を、Aで選択した接続先Bの設定済みPJへ送る。固定版の順序は `commands/work.ts:70–82`、受け取り・エンジンへの登録と案内は `SessionTransfer.ts:120–165` を使う。Rustの現行APIでは、アーカイブ公開と標準履歴登録を別々に確定できる。

## インターフェース

```text
sodactl work handoff --url URL [--ca-file ABS]
  --workspace UUID --pane UUID --run UUID --machine UUID --target-workspace UUID
```

- AはURLと `SODA_SESSION` で通常ログインする。sourceのworkspace・pane・runとtargetのmachine・workspaceは一意の現行UUIDを指定する。Bの資格情報は選択用APIの権限で運ぶ。CLIの終了時に両WSを閉じる。
- 成功JSONには `status`、`machine_id`、`workspace_id`、`project_dir`、`kind`、`session_id`、`receipt_id`、`directory`、`native_path`、`resume_argv`、書き出し時の `warnings` を含む。 `status` は `installed|existing|unavailable`。後半二つでは `native_path` と `resume_argv` はnull。終了コード0。
- 受領IDを取得する前の拒否・応答喪失は既存CLIの標準エラーJSONで返す。終了コードは入力2・認証3・その他1。書き出し開始と受領開始で応答を失った場合は、どの要求を確認できなかったかを示す。
- 受領ID取得後の失敗は同じ機器・PJ・会話・受領場所を含み、`status: failed`、`stage`、`error.code`、`archive_status: not_requested|rejected|unknown|sync_unknown|confirmed`、`install_status: not_requested|rejected|unknown|sync_unknown` を単一のJSONで返す。 `stage` は `export_read|import_chunk|source_report|import_finish|import_install` のいずれか。終了コード1。

## 現行接続・権限

1. CLIは既存 `client::server/http` を使う。URL・CA・証明書を検証した同じHTTP1のクライアントで通常AとA経由BのWSを開く。ハンドシェイク要求には `Origin`、現行セッション、`soda.v1` と既存ライブラリーのキーを使う。応答101、Upgrade、Connection、サブプロトコル、キーからの受理値と初回 `welcome` のUUIDを検査する。開通とwelcomeを合わせて10秒とする。接続ごとの受信上限は `runtime/ws.rs::STATE_BYTES` の値を使い、通常の応答は現行転送の型ごとの上限を守る。応答は現在の要求IDに一致するものだけを採用し、上限内の制御フレームと既知の通知を処理する。
2. Aの `/api/v1/agents/reported` から同一workspace・pane・runの `reported` 状態、engine・session IDを採用する。変更した報告、終了したrun、未報告は既存の拒否を返す。書き出しが返すIDとマニフェストもこの値で照合する。
3. BはAの現行一覧から開く既存機器scopeを使う。登録ID・世代・runtime ID・peerの接続IDとinstanceを既存の `machines::remote_read` と共通に確認する。Bの状態読取りとWSを同じscopeに固定し、Bの設定済みworkspaceのPJを使う。既存受領ワーカーがその設定と捕捉した物理実体を受付時に検証する。別世代の接続に継ぎ足さない。

## 転送と効果の扱い

1. Aの `work_export_start` の結果を現行 `Manifest` で検証し、Bの `work_import_start` に変更せず渡す。返されたUUIDと相対ディレクトリー名はマニフェストの元ペインIDと受領IDから再計算して照合する。
2. 原文から始め、マニフェスト順に宣言されたメモを一つずつ送る。返答ID、標準base64、64KiB以下、正しい残量・完了・次の位置を確認し、長さ0の資源を省く。転送は有界な一片とメタデータだけを保持し、原文のSHA-256をストリームで検証する。 `runtime/ws.rs::TRANSFER_PARTS_PER_SECOND` に合わせ、Aの読取りとBの書込みの各列はそれぞれ16ms以上間隔を置く。Aは既存の各読取りで現在のrunと報告を確認し、CLIは全片を送り終えてBに確定要求を出す直前にもAの通常の報告APIで同じrun・種類・会話IDを照合する。
3. Bの `work_import_finish` が正しいアーカイブ名で完了したら、同じscopeとPJで `work_import_install` に同じ受領IDとマニフェストを渡す。CLIは `require_current_receipt` を指定する。Bは同じWSで最後に確定を応答した受領と照合し、その時のworkspace、設定世代と物理PJが今も一致していることを確かめる。応答の登録状態、保存先、エンジンの固定引数と引数境界を検証してから結果を出す。提示した引数は案内とし、CLIはそれを実行しない。
4. 時間枠は `runtime/work_transfer.rs::{START_TIME,READ_TIME,LIFETIME}` と `runtime/work_transfer/import.rs::FINISH_TIME` に従う。A・Bの各開始10秒、各片4秒、確定・登録はそれぞれ30秒。Aの書き出し開始要求を送る時点から5分を全体上限とし、各要求の期限は残りとの短い方とする。待機・Aの再報告照合も全体上限を守る。
5. 公開要求を試みた後の無応答や解釈不能な応答は `error.code: transport_unknown` とその工程 `unknown`。サーバーの `transfer_result_unknown` はコードを保持して `unknown`、 `transfer_sync_unknown` はコードを保持して `sync_unknown`。検証された通常の拒否はコードを保持して `rejected`。確定要求前の読取り・片・照合失敗は受領 `not_requested` とし、登録が失敗しても受領が成功していれば `confirmed` を保持する。受領が確認できなければ登録 `not_requested`。

## 受け入れ基準と試験

- AC1 — 固定版と同様のClaude・Codexの原文、64KiB境界、Claudeの2件のメモ・順序を `session_pair` で実OpenSSHからBに送り、A/B別の件数・受領時SHA-256・Bの書換えと案内付きの実出力を確認する。
- AC2 — Bの同IDの先行履歴と、登録だけができない環境を作り、標準出力の単一JSON・終了0、案内と両欄のnull、受領原文を確認する。設定済みの通常PJでの配布版の使い方を記す。
- AC3 — Aの報告取得直後の変更、最初の片後のrunまたは報告変更、Bの片後の接続世代の破棄、Bの受付前設定変更を計測し、報告取得直後の変更ではBへの受領開始0回、転送中にAのrun・報告やB接続を変更した場合は受領確定・履歴登録各0回とする。Bが受付前のPJ変更で受領確定を拒否する場合は確定要求1回・登録要求0回とし、ここまでのケースでBの新規アーカイブ・標準履歴とも0件を確認する。別の試験で、アーカイブ公開後に同じパスのPJ実体を置き換えてアーカイブを移し、確定・登録要求は各1回、アーカイブ1件・履歴0件、登録拒否であることを確認する。指定不明・拒否された入力と、宣言順の転送を分ける。
- AC4 — 計測用Bで、要求送信後かつBの公開受付前の物理切断は `archive_status: unknown` と `install_status: not_requested`、再選択でアーカイブ・履歴とも0件。受領公開直後の応答喪失は同じ状態でアーカイブ1件、履歴0件。標準履歴の配置後の応答喪失は `confirmed` と `unknown`、両方1件。公開後の2件では同じ物理OpenSSH接続を保ち、CLIのWSだけで応答を失う。各ケースでCLI終了1、受領IDと場所、公開要求の再送が無いことを確認する。
