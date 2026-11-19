# 設計 — 接続先の担当依頼から既存ファイルを編集する

## 資格と読み取り票

認証済み端末Actorの専用経路で、`workspace_id`、`request_id`、起動結果の `run_id`、`claim` を受け取る。通常の接続先ファイル操作と同じB側の `project_file_access` と元アプリ・Source・ProjectInstanceの検査を使う。固定プロジェクトを読み、認証を再確認する処理のなかで `ScopedReadTicket` にUUIDの `document_id` を付けて元依頼に保持する。ファイルの版は票に記録した既存のSHA-256を返す。内容が同じ別実体や読み直しは別の票になる。読み取りが許されたUTF-8通常ファイルでも更新できない属性なら `document_id: null` とする。

Bの記録は元依頼の期限内で、一依頼16枚、全体128枚まで。本文は応答または仕事の入力が一時的に所有する。発行するとき、該当する依頼または全体の容量に達していれば古い確定済みの票を回収できる。未使用・処理中の票だけで満杯の場合はbusyになる。引受の失効とPJの失効で公開する票を退役させ、すでに受理した実処理は終結まで所有する。

## 専用のB要求

専用チャネル `operator-requests` の許可表に、同じ `POST` の編集用の固定パスを三つ追加する。基点は `/api/v1/internal/work/operator-project-file-edit/`。ファイル位置は既存の `FilePath` で検証した1024バイトまでのPJ相対位置。本文は512 KiBのUTF-8。

| パス末尾 | 共通の認証情報に加える要求 | 正常応答 |
| --- | --- | --- |
| `read` | `read_id`, `path` | 同じ依頼・run・`read_id`・位置、本文、内容の版、更新可能なら `document_id` |
| `save` | `document_id`, `path`, `version`, `text` | 同じ依頼・run・位置の `WriteStatus` |
| `status` | `document_id`, `path` | 同じ依頼・run・位置の `WriteStatus` |

共通の認証情報はこの文書の「資格と読み取り票」の4項目。応答に `claim` を入れない。要求・応答の欄は閉じ、JSONの重複と相関違いを拒否する。`save` の入力と `read` の応答は `workspace_files::limits::LARGE_BYTES`、ほかの要求は4 KiB、ほかの応答は16 KiB。通常operatorの4 KiBの入力予算を保つ。Bの大きい入力を読む枠は同時2件に制限する。

すべてのIDは既存の小文字ハイフン付きUUIDで、nilは拒否する。`read_id` は呼び元が一回の読み取りに割り当て、応答の同じIDとの完全一致を確認する。`document_id` はBが発行したUUID。 `claim` は現行の非ゼロ32バイトの引受で、64文字の小文字16進で送る。 `version` は64文字の小文字16進SHA-256。読み取りの応答は返した本文の値と版を照合する。保存・状態の応答は同じ `workspace_id`、`request_id`、`run_id` と、`WriteStatus` 内の同じ `document_id`、`path` を照合する。

`WriteStatus` には `document_id`、`path`、`state`、`effect`、`cleanup_incomplete`、`error`、`version` の全欄が必要。許す状態は既存の定義に従う。

| state | effect | cleanup_incomplete | error | version |
| --- | --- | --- | --- | --- |
| `idle`, `queued`, `writing`, `committed` | `none` | `false` | `null` | `null` |
| `saved` | `replaced` | `false` | `null` | 保存後の版 |
| `failed` | `none` または `replaced` | 真偽値 | 不明を除く既存ファイルエラー | `null` |
| `cancelled` | `none` | 真偽値 | `file_cancelled` | `null` |
| `unknown` | `none`、`replaced` または `unknown` | 真偽値 | `file_result_unknown` | `null` |

状態の閉じたエラー語彙と組の検査は現在の定義を共有する。 [WriteStatus](../../../crates/workspace-files/src/status.rs)

## 書き込みを受け付ける順序

通常のWeb編集とBの編集が同じ物理保存の枠1件を使う。通常Webの待機は既存のキューを使い、保存の枠を待つ間も読み取りが進む。枠の解放で待機を起こす。Bは枠不足のときbusyで、票を消費しない。Bの読み取りと物理I/Oの共通枠は既存の2件を使う。

Bの保存受付で同じ認証、依頼、run、位置、`document_id`、内容の版を照合し、処理を一件登録する。すでに受付済みで送信本文のハッシュも一致する場合は同じ状態を返す。異なる本文で票を再利用すると競合する。保存成功を返す場合、応答の版と保存要求の本文を対応付ける。実コミット前に固定した親FD・ファイルの版と元の権限を再照合する。容量と作業の期限は既存の通常プロフィールの上限を参考に、本文読み取りは絶対2秒、書き込みの許可は受付から最大8秒とする。時間に達した後に新しい権限を認可しない。

## 結果と停止

Bの待機側が切断しても、受付済みのジョブが物理ワーカーを所有する。コミットの効果、後処理、必要なら不明を、通常と同じ `WriteStatus` の閉じた状態で返す。終結を記録する処理と実際のI/Oが資源を保持し、停止時は受付を閉じて実処理と回収まで待つ。状態照会と再送で物理書き込みを始め直さない。

## 受け入れ基準との対応

- AC1 実際の固定読取りによる票、同じBの認証、512 KiBの本文と最大エスケープを照合する。
- AC2 既存の状態・票の照合と固定保存を結線する。別資格、相対位置の違い、同じ内容の異なる実体、使用済み票を試験する。
- AC3 両方の保存を共通枠に結び付け、片方の保存中の別保存を抑止し、readが進むことを試験する。
- AC4 実際の置換、既知の失敗、不明、回収、同じ資格での照会を確認する。
- AC5 Bの実端末Actorと実プロセスから、保存、競合、上限と通常の入口の拒否を確認する。

既存のフェンス、ファイル票、監視、専用チャネルとその上限の根拠を調査に記録した。 [調査](research.md)
