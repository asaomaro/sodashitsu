# 設計 · Linuxローカルの予約をWeb・端末版から運用する

## 方針

[要件](requirements.md)を、現行の通常ログインのRESTと管理WebSocketに結線する。サーバーの時刻計算・保存・実行を共有し、両画面では入力と確定状態の表示を扱う。日時と履歴の形式はRust版の現行契約を使う。

## 依拠する既存の事実

- R1。固定TS `176b20258b2082fa92b70abebc07e08e3023caef` のWebは、選択した予約の編集・有効切替・今すぐ実行・確認付き削除・履歴の絞り込みを持つ。通常と狭い画面を実ブラウザーで確認している。端末版は一覧・編集・履歴からEscで戻り、削除は同じ行の再確認、実行・有効切替・保存は専用キー、本文は複数行貼り付けに対応する。 [固定Web画面](/workspaces/sodashitsu-main-live-assistant-agents/packages/web/src/schedule/ScheduleView.vue#L148) [固定端末版](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/ScheduleView.ts#L240) [実ブラウザー試験](/workspaces/sodashitsu-main-live-assistant-agents/packages/e2e/src/specs/schedule.spec.ts#L2)
- R2。固定Webは `datetime-local` にブラウザーの現地日時を分精度で表示し、`new Date(value).toISOString()` でUTCへ変換する。端末版は既定・保存済み時刻をUTCのISO文字列で表示し、編集文字列を `new Date` で読むので、明示オフセットを尊重し、オフセットなしの日時は端末プロセスの現地時刻になる。固定式をNodeで再現し、東京の `2026-11-28T14:15` は `05:15Z`、NYの秋の重複 `2026-11-01T01:30` は先の `05:30Z`、春の欠落 `2026-03-08T02:30` は1時間進めた `07:30Z` と確認した。新規の既定時刻は両版とも約5分後。 [固定Webの変換](/workspaces/sodashitsu-main-live-assistant-agents/packages/web/src/schedule/ScheduleView.vue#L53) [固定端末版の既定値](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/ScheduleView.ts#L107) [端末版の保存](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/ScheduleView.ts#L154)
- R3。固定版は操作を一度要求し、成功後に一覧を再読込する。切断時は共有接続が保留要求を拒否し、予約画面はエラーを表示する。専用の結果不明の表示や再開トークンは予約画面にはない。RustのWeb共通HTTP処理には送信後の失敗を `outcome_unknown` とする経路があり、サーバーは受け付けた操作の処理をHTTP応答の寿命から分離している。 [固定クライアントの切断](/workspaces/sodashitsu-main-live-assistant-agents/packages/client-core/src/net/Connection.ts#L466) [固定画面の操作](/workspaces/sodashitsu-main-live-assistant-agents/packages/web/src/schedule/ScheduleView.vue#L82) [RustのWeb HTTP](../../../web/src/client.ts#L326) [Rustの予約ブローカー](../../../crates/server/src/runtime/schedules.rs#L70)
- R4。Rustは `GET/POST /api/v1/schedules`、`PUT/DELETE /api/v1/schedules/{id}` と `POST /api/v1/schedules/{id}/run` を持つ。通常ログインのみで、登録と編集は現行 `Draft`、削除と手動実行は空の本文。書込み応答は `{id, revision}`、順に201、200、200、202。手動実行の `id` は予約IDでなく実行ID。編集は全定義の置換で条件付き更新の引数はない。 [認証と経路](../../../crates/server/src/runtime/http/schedules.rs#L18) [書込みと応答](../../../crates/server/src/runtime/http/schedules.rs#L75)
- R5。文書は `schema_version/revision/jobs/runs`。予約行は `id/draft/next_ms/updated_ms`、履歴行は `id/job_id/draft/started_ms/state`。履歴の `state` は `phase: running` または `phase: finished` と `kind/at_ms/exit_code/output`。無効な予約は次回がnull。手動実行は次回を変更せず、削除は履歴を保持する。管理WSは引数なしの `schedules_subscribe` で `revision` を返し、後続の `schedules_changed` は最新値にまとまることがある。 `schedules_unsubscribe` と切断で購読が終わる。 [保存文書](../../../crates/schedules/src/state/wire.rs#L16) [行と状態](../../../crates/schedules/src/state.rs#L13) [手動実行と削除](../../../crates/schedules/src/state.rs#L252) [購読](../../../crates/server/src/runtime/ws.rs#L1986) [更新通知](../../../crates/server/src/runtime/ws.rs#L1218)

## 接続と画面の振る舞い

1. Webは既存のローカル認証済みクライアント、端末版は既存のループバック接続とCookieでRESTを使う。更新通知は同じサーバーの通常管理WSから受ける。RESTの読取り・書込みとWSの購読応答・イベントを、画面の寿命、認証世代、物理WSの世代の組に束縛する。認証の失効や物理切断でその組を失効させ、遅れて到着したREST応答とWS通知を破棄する。新しい接続では旧世代の採用済み改訂も必要改訂の下限も引き継がず、購読応答の改訂を起点に一覧を取得する。同一世代では採用済み改訂より古い一覧を破棄する。購読・イベント・現行の成功応答が示す必要改訂を最新値にまとめ、一覧がその改訂に達していなければ読み直す。並行する一覧取得は一件までとし、手動更新にも同じ規則を使う。画面の閉鎖で購読を解除する。ローカルの管理画面を遠隔接続に流用しない。 [WebのHTTP共通処理](../../../web/src/client.ts#L326) [端末版のHTTP接続](../../../crates/tui/src/connection.rs#L444)
2. 読取りは現行文書の型を検査し、8 MiBまでの予約文書を読めるよう当該経路の上限を指定する。端末版は `crates/schedules::Document::parse` と `Draft` の再利用を優先する。Webも現在の型、UUID、日時・改訂の整数を検証し、正確に扱える範囲の改訂のみを世代判定に使う。公開DTOや保存形式は変更しない。 [Rust型と上限](../../../crates/schedules/src/state/wire.rs#L7) [端末版の既存取得上限](../../../crates/tui/src/connection.rs#L465)
3. 画面は現在のローカル構成からworkspaceと通常ペインのUUIDを取り、指示の候補に現在のClaude Code・Codexの観測を使用する。端末版はworkspace選択と待機一覧で使う通常管理接続から構成と現在のrunを取得する。コマンドはworkspace、エージェント指示はpaneを選ぶ。対象を種類の切替で見直す。削除済みの選択を別の対象へ暗黙変更せず、修正できる状態を保つ。入力には `{label, enabled, trigger, action, timeout_seconds}` のみを送る。有効切替は現在表示している確定定義の `enabled` を変更し、編集中の下書きは自動更新で上書きしない。同時編集への比較更新は現行APIの契約外。 [定義の型と上限](../../../crates/schedules/src/definition.rs#L81) [保存時の対象検証](../../../crates/server/src/runtime/schedules/owner.rs#L147) [端末版のworkspace選択](../../../crates/tui/src/view/tab.rs#L1173)
4. Webは現地分表示を継続する。日時を変更した場合は現地日時からUTCのUnixミリ秒に変換する。端末版はUTCのISO文字列を既定表示とし、明示されたオフセットを優先する。オフセットなしのISO日時は端末の現地時刻とし、時差の重複・欠落は固定版の挙動に合わせる。端末版の変換には既にlockfileにある `jiff` の型と互換の曖昧時刻解決を使う。Web・端末版とも、日時欄が未編集なら表示文字列を解析せずに読み取った元のミリ秒を保存に使う。編集時は不正な暦日、時刻やオフセットの範囲、UTCミリ秒の桁あふれを送信前に報告し、間隔・期限・本文のバイト上限は現行定義に揃える。 [UTCミリ秒の範囲](../../../crates/schedules/src/definition.rs#L10) [固定Webの表示](/workspaces/sodashitsu-main-live-assistant-agents/packages/web/src/schedule/ScheduleView.vue#L53) [Rustの依存ロック](../../../Cargo.lock#L1669)
5. 保存・切替・削除・手動実行は明示操作につき一回。送信前の同期処理で対象と操作の組の保留を確保する。既存予約は予約ID、新規登録は開いている下書きを対象として使い、クリックとキーなどが重なっても同じ組の二件目を送らない。正しい成功応答のIDと改訂で再読込し、手動実行は同じ実行IDの履歴へ進む。受付済みの202だけで成功を表示せず、履歴に記録された状態を使う。明示拒否は理由を表示する。一度送った後の物理WS切断や認証世代の終了、HTTPの切断・タイムアウト・成功応答を検証できない場合は受付結果不明として決着させる。旧世代の成功応答は、新しい画面状態や予約・実行IDの確定に使わない。 操作が確定・拒否・不明のいずれかに決着したら保留を解除する。受付結果が失われた場合は最新の一覧・履歴を取得できるようにし、候補履歴を別の既知の実行として扱わない。照会・再接続・画面再表示で変更や実行を自動再送しない。 [実行と保存の順序](../../../crates/server/src/runtime/schedules/owner.rs#L234)
6. 予約・履歴の選択をIDで保持し、入力中の操作は背後の端末へ流さない。Webは通常画面の予約入口と狭い画面の同じ操作を提供する。端末版の一覧・編集・履歴は既存の表示と入力処理を利用し、明示の閉鎖で元の端末へ復帰する。履歴は開始時に保存された `runs[].draft` の名前・対象・本文を使い、予約を後から編集・削除してもその回の表示を保つ。本文と出力は文字で表示し、終了コード、時刻、状態を区別する。実行履歴の `failed` は実行失敗、`interrupted` は中断、`unknown` はPTYへの送信結果不明として表示する。`sent` は端末への送信を示す。APIの受付結果不明は操作の表示に出し、確定した実行行の状態やIDを推定しない。 [開始時の定義保存](../../../crates/schedules/src/state.rs#L279) [実行状態の意味](../../../crates/schedules/src/state.rs#L66)

## 受け入れ基準との対応

- AC1: 実ワークスペース・ペインを対象に、両画面から2種の実行内容と2種の時刻形式を現行RESTへ送る。東京の変換、ISOの明示オフセット、夏時間の重複・欠落、不正な暦・範囲、Webと端末版の双方で未編集の元ミリ秒を保存値で照合する。T1〜T4。
- AC2: 実画面の保存・切替・削除・手動実行とサーバーの一覧を照合する。未来の実行予約で手動実行前後の `next_ms`、時刻到来後の一回の無効化と定期の次回を確認する。T1〜T4。
- AC3: 実シェル出力と既存フックを使う実PTYで、`runs[].id`、指示本文とEnter、実行の失敗・中断・送信結果不明を観測する。予約を編集・削除してから通常再起動しても、同じ実行IDの開始時の名前・対象・本文・結果が読めることを確認する。受付不明は操作側に表示され、履歴の `unknown` とは別に観測できる。T2〜T4。
- AC4: 二つの通常接続で実際の改訂を観測する。同一世代で採用済みより古い一覧を退け、必要改訂に届かない一覧から再読込する。物理接続と認証を切り替えた後に旧RESTの一覧・成功応答と旧WS通知を遅らせ、新世代の表示・必要改訂・選択に反映しないことを確認する。新接続で低い改訂を受理する比較と、同じ対象・操作のクリックとキーが同時でも要求一回の観測を含める。手動実行が受理された後でHTTP応答を遮断し、短い実コマンドが終了して実行枠が空いてから再接続する。同じ予約の実行が一回、再接続後の追加POSTが0回、履歴を参照できることを観測する。隔離した比較では切断した操作を再接続時に再送するよう変更し、同条件の試験が追加POSTを検出することを確認する。T1〜T4。
- AC-I1: Web・実TTYの入口から一覧、編集と履歴の開閉を操作し、端末へ戻る。T2〜T4。
- AC-I2: 同じ予約を編集・取消・削除確認し、確定時の送信数を実接続で数える。T2〜T4。
- AC-I3: ブラウザーのキーボードと外側PTYのキー・複数行貼り付けで操作する。T2〜T4。
- AC-I4: 二つの接続の更新中に選択を保ち、閉鎖時のフォーカスを操作で確認する。T2〜T4。
- AC-I5: 予約画面のキーと復帰後のキーを実PTYで区別し、狭いWeb画面から確定と履歴を操作する。T2〜T4。
