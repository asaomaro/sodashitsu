# 通常CLI・TUIの会話作業先とメモの仕様

## 概要と設計方針

Linuxの通常認証から、元の会話を特定し、設定済みのローカルPJを確認して固定する。その固定版に紐付く元ペインのメモを一覧・読取り・作成・更新できる。保存後や再起動後は現在の会話と固定を照会してメモを読み戻す。通常のworkspace file・Gitは従来どおり明示したworkspaceを対象にする。[要件](requirements.md)

確認と変更が別の要求になるため、サーバーは確認時の元会話と対象PJを短命の確認IDに対応付ける。既存の固定・メモ処理にその証明を渡して受付と公開の両方で照合する。既存の固定版は保存済みレコードのCAS、メモの本文版は指定ファイルのCASとして使う。確認IDは通常セッションに属する一時状態とし、保存文書には含めない。クライアント側の直前再読取りだけでは受付前の競合が残る。署名付きデータをクライアントへ持たせる方式は、今回必要な失効と一回限りの変更を単純化しない。[調査 F1–F4](research.md#通常認証と会話の固定q1) [一次資料 P1–P8](primary-notes.md#L7)

## 対象範囲と依拠する既存の事実

| 実装範囲 | 再利用するもの |
| --- | --- |
| protocolと通常HTTP | `crates/protocol/src/{work_binding,work_memory}.rs` の完全UUID、厳密なJSON、固定・本文の版。 `crates/server/src/runtime/http/work.rs` と `work/memory.rs` の通常認証・要求制限・有限エラー。[A1–A2](research.md#実装アンカー) [P20](primary-notes.md#追加アンカーroot追読) |
| serverの受付と状態 | `runtime/work_binding/{mod,transaction,document,memory}.rs` のBroker、4枠と5秒、writer、`Project`、保存と本文CAS。 `runtime/panes/work_binding.rs::BindingScope` と `runtime/caller.rs::CallerGrant` の実run・報告版・セッション・接続の証明。[A3–A5](research.md#実装アンカー) |
| 通常CLI | `crates/sodactl/src/workspace.rs` の通常分岐と失敗出力、`machines.rs::Server` の通常HTTP。担当ペイン用MCPのメモは `project_read.rs::observe_memory` を使い、通常側の新コマンドはこの権限を使わない。[A6](research.md#実装アンカー) |
| 通常TUI | `crates/tui/src/connection/{tab,local_workspace}.rs` の現在一覧と有界HTTP、`view/tab.rs::Signals`、`view/tab/local_workspace{.rs,/ui.rs,/editor.rs,/render.rs}` の操作・編集・復帰、予約画面の確認状態。キーと表示の境界は `input.rs::route_key`、`input/extended.rs::ExtendedKey`、`interactive.rs`、`view.rs::Controls` と通常tabの操作処理。[A7・A9](research.md#実装アンカー) [P22](primary-notes.md#L46) |
| 手順と検証 | `docs/{sodactl,tui,work-binding,work-memory}.md`、既存のHTTP・保存・実run試験、通常TUIの両起動と実内外PTYを使うスモーク設備。[A8](research.md#実装アンカー) |

## インターフェースとデータ構造

### 通常HTTP

同一サーバーの `POST /api/v1/work/binding` と `POST /api/v1/work/memory` を現行契約として更新する。旧形の無確認の変更要求は400にする。担当ペイン用MCPの独立した経路はこの契約の対象外。すべて `application/json`、通常Cookie、既存Host/Origin検証を使い、ブリッジ側の入口は従来の扱いを保つ。

全要求は `action` と元の `workspace_id`、`pane_id`、`run_id`、`connection_id` を持つ。IDは完全な小文字UUID。`connection_id` は通常CLIでは明示的な `null`、通常TUIでは現在の管理WSのID。通常TUIの接続IDを指定した要求は、その通常セッションが所有する実接続であることを検証する。各アクションの必須項目は次のとおり。

| ルート | action | 必須の追加項目 |
| --- | --- | --- |
| binding | `read` | なし |
| binding | `prepare` | `intent`、`expected_revision`。 `intent=set` だけ `target_workspace_id` も必須。 `set` の期待版は初回のみ `null`。 `clear` と `memory` は完全な固定版UUID |
| binding | `set` | `context_id`、`target_workspace_id`、`expected_revision`。期待版の条件はprepareと同じ |
| binding | `clear` | `context_id`、`expected_revision`。 `null` 不可 |
| binding | `check` | `context_id`、`expected_revision`。元の `memory` 確認IDと現行の固定版を照合する読取り |
| memory | `list` | `context_id`、`binding_revision` |
| memory | `read` | `context_id`、`binding_revision`、`name` |
| memory | `write` | `context_id`、`binding_revision`、`name`、`expected_version`、`text`。 `null` は新規作成、64桁の小文字SHA-256はその版からの更新 |

固定の成功応答は `version:1`、`action`、元の4項目、既存の `status` と `revision`、会話の `report_state`（`awaiting_report`、`ended`、`reported`、`unsupported`）と `engine`（`claude`、`codex`、または `null`）を持つ。`bound` の場合だけ `target_workspace_id` を持つ。`stale` の場合は `stale_reason`（`source_changed`、`project_unavailable`、`project_changed`）で現在の会話が合わない、対象が見つからない・使えない、PJの実体・設定が変わった場合を区別する。古い固定の解除画面には実行中の元・古い固定版・現在状態を出す。古いPJのパスは表示用に復元しない。prepare成功には `intent`、確認した `expected_revision`、`context_id`、残り時間の `expires_in_ms` を追加し、`set` と `memory` の場合だけ `project:{workspace_id,path}` を返す。初回の `set` や別PJへの変更では `project` が候補、`target_workspace_id` が現在の固定先なので別々に表示する。通常認証で閲覧できる設定パスだけを返し、会話ID・内部の実体識別情報・Cookieは返さない。

`check` の成功応答は固定の通常項目に要求と同じ `context_id` と `intent:"memory"` を加える。 `status:"bound"` と `revision` が要求の期待固定版に一致する場合だけ成功とし、クライアントはこれら、元の4項目、対象workspaceと `action:"check"` を照合する。設定パスは含めない。

メモの成功応答は `version:1`、`action`、元の4項目、`context_id`、`binding_revision` と既存のアクション別結果。共有パーサーで完全な形、重複キー、期待アクションと元・接続・確認ID・版・名前の対応を検査し、読取本文と返却版、保存送出本文と返却版もSHA-256で照合する。固定の要求上限と通常応答は1 KiB、設定パスを含むprepare成功応答だけ64 KiB。prepareが応答上限内に符号化できない場合は確認IDを発行せず既存の入力エラーを返す。メモは要求・応答とも2 MiB、本文256 KiB、名前128バイトと元ペインごと200件の既存検査を使う。成功応答と準備情報をキャッシュさせない。

メモの物理アクセスは `runtime/work_binding/memory.rs::{Access::read,io_error}` と `memory/directory.rs::{validate_dir_parts,validate_file,Area::verify}` を維持する。symlink・非regular・複数hard link・別owner・禁止mode・読取不能は公開前に409 `work_unsupported` で拒否し、権限を緩和して再試行しない。ディレクトリは `.soda` の他者書込と下位private領域の他者アクセス、ファイルは他者アクセス・実行bitを拒否し、所有者の必要な読取/探索権限を検査する。検証後の実体差替えは409 `work_changed`。書込みの効果が発生した後の失敗は下記の `unknown` が優先し、拒否を成功や未送出に読み替えない。

### 確認IDと受付

- サーバーがUUIDを生成し、Broker内のメモリーに、発行した実セッションのowner、接続IDまたは `null`、元の `Scope` と捕捉した `BindingScope`、用途、確認した固定版を記録する。設定とメモは確認時に捕捉した `Project`（対象workspace・設定世代・実体）も保持する。解除は消すレコードの固定版と元の会話報告を捕捉する。解除先のPJ実体を条件にすると、差し替えで無効になった古い固定を消せなくなるため、解除にPJの証明は要求しない。
- 固定の状態読取り、準備、確認IDの検査、変更、メモは既存枠のうち1枠を使う。準備は現在の固定版を照合し、設定の場合は報告済みのClaude Code/Codexと対象PJを取得する。メモの準備は現行の `bound` と一致する版を必要とする。解除の準備は同じlive runに期待版の記録があれば、元が未報告・終了・staleでも成立する。元の報告状態または報告版が準備後に交代した場合は、解除もやり直す。
- IDは発行から5分の単調時計で失効する。サーバー全体128件、通常セッションごと16件を上限とし、発行・検索時に期限切れと失効した認証ownerを除去する。認証ownerの整理にはアイドル時の最終利用時刻を更新しない `CallerGrant::owner_current` を使う。実接続付きIDは接続失効時に利用不可となり、発行・検索時はlookupより先に同じ整理で除去する。受付時点で失効済みの実接続に属するIDは404 `work_not_found` とする。定期巡回は行わない。上限到達は429。情報の検索・確保にだけロックを使い、Hub呼出し・ファイルI/O中は保持しない。サーバー終了時に発行・受付を閉じて表を空にし、受付済みジョブは既存のdrainで完了させる。再起動後は新しい確認IDを取得する。
- 設定・解除は一回限り。同じowner・scope・接続・用途と要求値が一致し、処理枠を取れた変更だけを、受付時に原子的に取り出す。入力不正、別owner、用途違い、枠不足では取り出さない。取り出した後は失敗や応答喪失でも戻さない。メモの確認IDは有効期間内に同じ固定版のlist/read/check/writeで再利用できる。各書込みは独立した本文の期待版とその場の明示操作を要し、期限延長や書込みの再送は行わない。
- 受付で実セッション・接続、scope、元の報告版・run、固定版を確認する。対象PJは準備済みの証明を使い、現在の設定世代と実体を照合する。現在のPJだけを取り直して準備済みの証明を置き換える処理は入れない。変更は既存writerで同じ固定版と本文版を再検査し、公開の直前に接続・run・元の報告版と対象PJの証明を照合する。既存のpublish guardに接続の条件を合成し、失効が公開より先なら拒否する。公開済みの効果は既存ジョブが終結させる。期限は新たな受付を止め、受付済みジョブは既存の5秒の期限と公開時検査に従う。
- 正常な再起動で保存済み固定文書とメモを読み直す。同じkind・会話の再報告と同じ物理PJを新しいlive runで確認した後にメモを準備できる。固定版が同じでも、旧runや旧セッションのIDの使用は拒否する。

### 通常CLI

コマンドは以下。全行に `--url URL [--ca-file ABS]` と、元を明示する `--workspace UUID --pane UUID --run UUID` が要る。通常の `SODA_SESSION` と通常HTTPを使う。 `--expect-revision none` は初回の設定または設定準備だけで使い、HTTPの `null` に変換する。コマンド間で同じ通常セッションを使えば確認IDをそのまま使える。先行CLIプロセスや別の管理WSを起動し続ける必要はない。

```text
sodactl workspace binding status
sodactl workspace binding prepare set --target-workspace UUID --expect-revision UUID|none
sodactl workspace binding prepare clear --expect-revision UUID
sodactl workspace binding set --confirm UUID --target-workspace UUID --expect-revision UUID|none
sodactl workspace binding clear --confirm UUID --expect-revision UUID
sodactl workspace memory context --binding-revision UUID
sodactl workspace memory list --context UUID --binding-revision UUID
sodactl workspace memory read NAME --context UUID --binding-revision UUID
sodactl workspace memory write NAME --context UUID --binding-revision UUID --expect-version new|SHA256 < FILE
```

`binding status` が元の報告と固定状態を返し、`prepare` は表示可能な元・先・期待版と確認IDを返す。利用者は返った値を確認し、設定・解除で `--confirm` を明示する。`memory context` は `intent=memory` のprepare。書込みは `--expect-version new` で新規作成、読取で得たSHA-256で更新する。本文は標準入力から256 KiBまで取得し、原文をUTF-8として検査する。完全ID・必須/重複フラグ・版・名前・本文は送出前に検査する。

成功は標準出力に `{phase,result}` のJSON一行と終了0。 `result` は検証済みのサーバー応答。 `write/set/clear` の厳密に検証済みの成功だけを `phase:"committed"`、照会を `"observed"`、準備を `"prepared"` として返す。失敗は標準エラーに `{phase,code,known}` のJSON一行で、 `known` に判明している元・対象・固定版・メモ名・期待版・送出本文のSHA-256を入れる。本文と認証情報をエラーに含めない。入力エラーは終了2、通常認証の拒否・失効は3、その他は1。送出後401の変更要求は終了3でも `phase:"unknown"`。変更を伴わない準備・照会で応答が得られなかった場合のphaseは `"unavailable"`。結果不明のメモはまず `binding status` を取り、同じ元と固定版が有効なら新しい `memory context` を明示取得して同名を読む。現在状態として表示し、元の書込み成功を推定しない。

## 通常TUIの振る舞い

- 引数なし・明示state-dirの通常Linuxローカル接続で `Ctrl+B` に続く小文字 `b` から起動する。現行のキー調査では割当が空いている。固定pane/tabとSSH側ではこの画面を開かず、その操作を手元へ代行しない。通常TUIが現在確認している所属・アクティブpane・runと管理WSを元にし、初期画面は現在の報告と固定状態を照会する。[P14](primary-notes.md#L23)
- 固定の画面は元のworkspace/pane/run、報告状態、現在の固定版と有効な固定先IDを表示する。`b` で現在のSessionDocumentから設定済みPJ候補を開き、上下・PageUp/PageDown・Enterで選ぶ。 `c` は解除準備、`m` は現在の固定からメモ一覧、`r` は現在状態の明示再読取り。設定の確認は準備済みの元・版・候補パス、解除の確認は準備済みの元・版・現在状態を表示する。別の入力バッチの単独 `y` で確定する。Esc・`n`・Ctrl+Cは取消。Enterや貼付による確定は受け付けない。状態が変わったら候補を再取得し、確定し直す。
- 一覧で上下・ページ送り、Enterで読取り、`n` で名前を入力して作成、読取画面の `e` で編集する。編集画面の見出しに元・固定先・名前・期待版を常時表示し、`Ctrl+S` でその対象に対して一度の明示保存を送る。送出済みの処理がある間のキーリピートは次の保存にしない。既存Editor/描画を使い、メモは変更と貼付の前に256 KiBを検査する。ファイル編集には従来の512 KiBを渡す。Enter、TAB、貼付は編集画面の本文入力。表示だけを安全化し、保存は元のUTF-8とCRLF・TABを保つ。狭い画面では対象を確認できる表示を優先して、それも収まらない間は保存を無効にする。
- 読取要求は画面の世代に属し、階層離脱や対象交代で取り消す。変更送出直前に元のrunと管理接続を確認し、送出した処理は画面の外でも通常TUIの所有するジョブとして追跡する。`Signals` に本機能の送出済み変更を最大1件と本文を持たない直近4件の結果を保持する。送出ジョブは最大1件分の本文を所有する。未確認の結果を捨てる必要がある場合は追加の変更を止めて先に確認・破棄を求める。一覧・確認画面を閉じても送出済みのI/Oと追跡は独立して終結し、その結果を別対象の画面に採用しない。
- 書込み記録は元のworkspace/pane/run、物理接続、確認ID、対象workspace・固定版・名前、期待版、送出本文のSHA-256、編集の世代と版を持つ。確定済みの書込み応答で編集の基準版を更新できるのは、その記録が現在の画面・所有者・内容版・編集版にすべて一致し、同じ確認IDの `binding check` が現在性を確認した場合だけ。checkを待つ間の画面/接続交代でもこの条件を再検査する。設定・解除の成功応答は操作の記録に置き、現行固定欄は新しい状態の照会で更新する。サーバー側の照合以後に入れ替わる可能性があるため、画面の状態だけから次の書込みを認可しない。
- `Ctrl+R` で直近の記録を開き、選択した行の `r` で明示的に現在状態を照会できる。メモは同じ元と保存済み固定版を照会し、新しい確認IDを取得して同名の現在内容と版を表示する。確認IDを新しく取れない場合は既知の元・対象・版を示して終了し、別PJを検索しない。同じ内容が見つかっても結果不明の記録を成功に変えたり、下書きを保存済みにしたりしない。 `a` は観測した本文を編集の基準に採用する操作。現在の所有範囲を再検査し、既存の未保存分を置き換える場合は確認を出す。旧下書きの本文があれば、記録から読み取り専用で確認できる。
- 未保存の本文を持つ階層でEscや対象切替を行うと、編集を続ける／元の対象付きで保持して閉じる／破棄の選択を出し、初期値は編集を続ける。下書きは本機能で最大1文書とし、原文と編集後の本文をそれぞれ最大256 KiB保持する。現在の読取り・再照会用本文は別に最大1件、256 KiBで、過去の結果には移さない。すでに下書きを保持している間は別メモの編集・作成に入る前に記録の確認または明示破棄を求める。対象・報告・物理接続の交代では現在の下書きを元の対象付きで読み取り専用に退役させる。新しい接続で同じIDが見えても古い下書き・確認・入力を復活させない。
- 開閉、確定、結果採用の境界で既存の入力隔離を使い、同read末尾、分割UTF-8・paste・escape、mouse/wheelを背後のPTYへ送らない。プレーンキーとCSI-uで `Ctrl+B b` の開口、編集制御、貼付を結線し、メモ画面の貼付上限は256 KiBとする。 `input/extended.rs` の受入条件を追加し、`view.rs::Controls` の固定表示モードでは通常画面のアクションを起こさない。overlay中は通常入力を停止する。閉じたら元の現在のrunの最新描画とACKの後に新しい入力を受ける。元runや物理接続を失った場合は同じ復帰の証明を改めて得るか、明示再選択または元対象を示して終了する。終了シグナルでは既存のTTY復元を優先し、新規要求や自動再送を行わない。追跡情報はTUIプロセス内にとどめ、CLIとTUIの利用手順に終了前の照会方法を記載する。[P22](primary-notes.md#L46)

## エラー処理と所有

| 場合 | サーバーと表示の扱い |
| --- | --- |
| 送出前の不正入力・対象交代・接続不成立 | 送出せず `before_send`。TUIでは期限切れ・タイトルの対象変更・現在状態を確認する案内を示す |
| 確認IDの期限切れ・使用済み・版や対象の不一致 | 表に存在しないID、期限切れ・使用済み・別owner、およびlookup前に整理される失効済み接続のIDは404 `work_not_found`。存在する同じownerのIDに対して元・指定接続・用途・期待値が一致しない場合、または元report/run・対象PJの捕捉済み証明が失効した場合は409 `work_changed`。受付後の接続失効は既存の公開前拒否・公開済み効果不明の規則に従う。追加のID詳細は返さない |
| 認可済みの古いrun、対象なし、報告未成立、PJの非対応、本文上限、枠不足 | 既存HTTPの有限なstatus/codeを守る。 `work_stale`、`work_not_found`、`work_changed`、`work_unsupported`、`work_memory_limit`、`work_busy` は該当時点の拒否を表示する |
| 有効な変更応答 | 厳密な対応を確認した成功は `committed`。書込みで同一内容のno-opは保存先に同じ版が確認された確定応答として扱う |
| 送出後の切断・期限・401・不正/未知応答・効果不明 | `unknown` と既知の対象を報告する。公開済みか部分効果がある可能性を残す。変更応答で `rejected` とできるのは、既存の有限なstatus/codeのうち `work_invalid`、`work_not_found`、`work_stale`、`work_changed`、`work_unsupported`、`work_busy`、`work_memory_limit`、および送出先の共通preflightの明示的なHost/Origin拒否を厳密に検証した場合。送出後の `work_timeout`、`work_cancelled`、`work_io`、`work_internal`、`work_binding_outcome_unknown` は保守的に `unknown` にする |
| 明示再照会 | `observed` と観測した現在値を表示する。確定応答の受領、旧確認の復活、再送の指示には使わない |

サーバーが受理後に応答待ちのクライアントが離れた場合は、既存Brokerの取消通知と公開段階の判定を使い、公開前なら中止できる。公開中は実I/Oの終結まで枠を保持する。独立したメモ変更ジャーナルや結果IDは作らない。TUIの画面・入力、クライアントの応答追跡、サーバーの受付済み処理はそれぞれ所有者を持つ。[P3](primary-notes.md#L9) [P10](primary-notes.md#L16) [P20](primary-notes.md#追加アンカーroot追読)

## 受け入れ基準との対応

- AC1: 通常CLIの完全ID・セッションと、両通常TUI入口の現在の管理接続・実run・SessionDocumentのPJ候補から元・先を取得する。報告と固定の読取り、準備、明示確認、設定・変更・解除・再照会と利用不可の理由を検証する。
- AC2: 実report-hookで同じrun内の会話を交代させ、通常PJ設定・実ディレクトリ差替え、別の固定変更、停止・接続切断・失効も入力にする。確認から受付前の遅延、受付後の公開前、返信後の画面採用前で別々に起こし、ABAと旧要求・応答・入力の不採用を観測する。
- AC3: CLIの明示名と標準入力、TUIの名前入力・UTF-8編集・貼付、実読取で得た本文版を使う。初回と更新、CRLF・TAB・日本語、競合する別クライアントの更新、別固定版、上限、実ファイルのリンクと権限を確かめる。
- AC4: 変更受付前と送出後の切断、実効果の有無、確認できない応答、画面の閉鎖を隔離設備から与える。送出回数と実ファイルを観測し、元・固定版・名前・本文版で明示再照会する。一致しても下書きが自動採用されないことを確認する。
- AC5: 隔離サーバーで実ペインと設定済みの別PJを作り、固定からメモ作成・編集・保存を行う。通常再起動と同じ会話の再報告後のメモの実バイト、解除後の拒否、通常workspace file・Gitと担当ペイン用MCPを照合する。
- AC6: 固定した配布pairで通常CLIと両通常TUI起動を実TTY・PTYにつなぎ、既存HTTP、通常PJと入力の回帰を含める。確認照合の除去、受付後の公開時照合の除去、古い応答の採用などを意味のある実負対照にし、保存済み正例の同じバイナリーで復元を確認する。コミット済み別worktreeの正式スモーク、cross、独立最終と修正時の再点検の結果を記録する。
- AC-I1: 実TTYの `Ctrl+B b` とEscを入力し、元・先・状態、階層の戻り、未保存時の初期選択と元対象付きの保持を画面で確認する。
- AC-I2: 固定・解除の確認画面に単独 `y`、Enter、取消、貼付を個別に送り、確定結果とPTYの実受信を比較する。版と対象を表示したメモ編集画面では `Ctrl+S` の明示操作から保存が一度だけ送られ、Enter・貼付は本文だけを変えることを確認する。
- AC-I3: 設定済みPJ一覧と複数行・長い名前のメモを用意し、実キー、狭幅・リサイズで一覧から保存・結果照会・復帰まで進める。
- AC-I4: 実内外PTYから閉鎖・run停止・接続失効を送り、選択を勝手に変更しないこと、再描画とACK後の同runへの新入力、明示再選択の条件を観測する。
- AC-I5: プレーンキー・CSI-u、同readの連結キー、分割paste・UTF-8・escape、mouse/wheel、遅延応答を実TTYと遅延設備から与え、旧画面・新画面・PTYへの漏れを観測する。既存PJ/ファイル/Git/送信/質問の操作も同じ配布物で確認する。
