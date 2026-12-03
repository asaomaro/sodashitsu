# 調査：Linux端末版でテキストの質問フォームに答える

固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` と、変更前のRust `a4395b10a0115986abada31a86f3590759129071` を対象とした。TypeScript欄は主担当が直読した定義とテストに基づく。 [一次資料の記録](evidence/research-sources.json)

## 調査の問い

- Q1。6形式で使える初期値、条件、補足入力と結果は何か。添付や成果物を含む質問はどの画面へ届くか。（AC1〜AC3、AC8）
- Q2。現行Rustの定義と回答の型、配信登録、実行・接続の範囲と上限はどこで決まるか。（AC1、AC3〜AC6、AC8）
- Q3。既存のキーボード操作、下書き、描画と入力の境界をどこまで引き継げるか。（AC5〜AC7、AC-I1〜AC-I5）

## 判明した事実

- F1（Q1）。固定版の端末は `single`・`multi`・`text`・`edit`・`rank`・`table` と複数問を表示する。先行回答で設問の表示を変え、必須項目の欠落は画面内で伝える。テキストの下書きはサイズ変更でも保持する。選択肢の行はラベルと説明を使い、コードやグループの専用表示はない。媒体・成果物は `AskController.add` が添付配列を確認して端末表示から除外し、ブラウザーが担当する。外部回答時の閉鎖と接続先変更時の世代管理もコントローラーにある。根拠は固定版 `docs/tui.md:378–380`、`packages/tui/src/app/TuiApp.ts:448,1551`、`packages/tui/src/modes/AskController.ts` の `add`、`packages/tui/src/modes/AskFormDialog.ts:145` の `rows` と `submit`、同名のテスト。
- F2（Q1）。固定版の `initialAskState` と `collectAsk` は単一・複数選択および自由記述の初期値、編集の初期文面、順位の候補順または指定順を扱う。表は利用者の選択、行の既定値、質問の既定値、最初の候補の順で採る。単一選択の未選択は省略し、複数選択は候補の定義順で集める。自由記述の前後と編集の末尾を整え、表示された設問の回答だけを集める。「その他」、任意コメント、フォーム全体の備考も操作と回答に含む。根拠は固定版 `packages/protocol/src/ask.ts:714–841` と `packages/tui/src/modes/AskFormDialog.test.ts`。
- F2a（Q1）。固定版は備考を既定で許可し、`false` で無効にし、文字列を入力欄の案内にする。コメントの可否はフォーム全体と設問ごとの設定に従い、自由記述と、備考なしで単一選択1問の組み合わせを除く。今回のRustにはこの既定に相当する項目がなく、現行の単純質問に影響する。根拠は固定版 `packages/protocol/src/ask.ts:432,747`、RustのF3、F5。
- F3（Q2）。現行Rustの `RawForm` は `title`・`intro`・`questions`、`Kind` は6形式を持つ。単一選択・複数選択・自由記述の初期値と「その他」・コメント・備考のフィールドは現行型に存在しない。`default` は順位の全候補順、表の候補と行別の値に使う。`edit` の初期文面は `text` で指定する。選択肢にはコード、言語、候補グループ、質問にはプレビュー等の指定がある。識別子は非空の制限付きASCII。未知のフィールドを拒否する。根拠は `crates/protocol/src/pane_question.rs:192–358` の `RawForm`、`Question`、`Rows`、`DefaultChoice`、`Kind` と `Question::valid`、`valid_choices`。
- F4（Q2）。現行Rustは表示条件の依存先IDが定義中にあることを検査する。回答の検査は定義順で行い、それまでに採用された回答のみを条件の判定に使う。複数の依存はすべて満たし、各依存の候補はいずれかに一致する。辞書型の表回答は条件に一致しない。非表示と未知の回答キーを拒否し、所定の必須入力・順位の順列・全表行の値を検査する。`answer_outcome` は同じ検証を経て編集の末尾を整え、`edited` を計算する。根拠は `crates/protocol/src/pane_question.rs:477–686` の `Question::{accepts,visible}`、`Form::{check,check_answers,answer_outcome,edited_ids}`。
- F5（Q2）。サーバーは `Full` と `Single` の質問画面を登録する。`Full` は両方を読み、`Single` は添付がなく1問・必須・文字候補1〜9件で条件やプレビュー等のない `single` のみを読む。リスト・本文・回答・変更通知は登録に従う。サーバーは現在の接続資格、登録の同一性、本文の同一性、発信元runを照合し、保留から一度だけ取り除いて結果を返す。期限・停止・発信元終了でも保留が終了する。根拠は `crates/server/src/runtime/questions.rs:103,256,398–489,548–581`、`crates/server/src/runtime/ws/questions.rs:98`、`crates/protocol/src/pane_question.rs:544`。
- F6（Q2）。現行TUIは `question_subscribe_single` を使う。登録後のリストと本文で要約・runの一致を照合し、変更通知で読み直す。本文の取得時に変更通知を受けた場合は更新前の本文を表示しない。回答は現在の質問IDとrun IDを使い、通信中・更新待ちは新規送信しない。起動時は初回のペイン投影に先立ち登録する。初回 `WorkspaceTab` は質問を有効化し、固定 `Pane`・`Tab` モードは有効化しない。マシン切替時はローカルだけで有効化する。初回と切替で条件が異なるため、SSH全般の質問対応はこのコード読解から確定できない。根拠は `crates/tui/src/connection/tab/questions.rs:79–267`、`crates/tui/src/connection/tab.rs:816,1346`、`crates/tui/src/view.rs:150–179,270–274`、`crates/tui/src/view/tab/machine.rs:120`。
- F7（Q2）。現行の定義上限は256 KiB、回答上限は48 KiB、1〜12問、選択候補と表行はそれぞれ1〜20件、`text` は2,048バイト、`edit` は10,000文字。定義と回答はJSONの深さとノード数にも制限がある。ペイン内CLIは定義を標準入力から上限付きで読み、ソケットの返答を現行 `Outcome` として検証する。Webの `pane-questions.ts` は種類ごとに定義の許可フィールドを検査する。根拠は `crates/protocol/src/pane_question.rs:14–34,83–118,405–469`、`crates/sodactl/src/pane_question.rs:69,159`、`web/src/pane-questions.ts:26–64,183–266,363–440`。
- F8（Q3）。現行Linux端末版は、質問画面へ移る際に端末送信を止め、描画後にフォーム用入力を解釈する。番号で選び、Enterで確定し、Escで取り消す。終了後の描画は元のタブの最新状態に戻る。現行のキー定義は番号、Enter、Esc、スクロールに限り、既存の入力テストは修飾Enterを確定として扱わないことを確認する。根拠は `crates/tui/src/view/tab.rs:2561,2581,2652,2669`、`crates/tui/src/input.rs:140,673,779`、`crates/tui/src/interactive.rs:1168`。
- F9（Q2）。汎用WebSocketのサーバー上限は1 MiB、管理クライアントのフレーム・メッセージ上限はドメイン文書上限4 MiB＋8,192バイト。256 KiBのフォーム本文を受ける経路にはこの範囲で余裕がある。回答用のWebSocket包絡は48 KiB＋256バイト、ペイン内CLIへの結果行は48 KiB＋1,024バイト。現在のWS引数は質問ID・run ID・操作と、回答時のみ `answers` を許可し、CLIは `Definition::parse` → `Open` → `Form::check_outcome` → `Outcome::encode` を通す。根拠は `crates/server/src/runtime/ws.rs:66`、`crates/management-client/src/lib.rs:42` と `loopback.rs:191`、`crates/domain/src/lib.rs:20`、`crates/server/src/runtime/ws/questions.rs:11,46–88`、`crates/protocol/src/pane_question.rs:14–18`、`crates/sodactl/src/pane_question.rs:69–109,159`。

### 操作パターンの比較（Q3）

| 画面 | 開く、閉じる | 確定、取り消し | キーボード、フォーカス |
| --- | --- | --- | --- |
| 固定TypeScriptの `AskFormDialog` | 対応質問を受け取ると表示する。他画面の回答や失効で閉じる。 | Ctrl+Enterで確定、Escで取消。必須の欠落は画面に表示する。 | Tab・上下で移動、Space・左右で選択、Ctrl+上下で順位変更。入力中のEnterは改行。下書きをサイズ変更でも保持する。 |
| 現行Rustの単純質問画面 | 有効な質問本文を取得して描画する。回答・失効後は現在のタブを再描画する。 | 番号で選んだ後、描画後のEnterで確定。Escで取消。 | 1〜9で選び、上下やページ移動で読む。フォーム中の入力はローカル操作として扱い、終わると元の端末操作へ戻る。 |
| 現行Rustの予約編集画面 | 予約画面内の操作で編集を開く。編集中のEscは一覧へ戻り、一覧のEscは画面を閉じる。 | Ctrl+Sで保存を要求する。複数行欄ではEnterで改行する。 | Tab/Shift+Tabで欄を循環し、カーソルをその欄へ移す。テキストの左右・Home/End・削除をローカル処理する。貼り付けで改行を保持できる。 |

根拠は固定版 `packages/tui/src/modes/{AskController,AskFormDialog}.ts`、Rust `crates/tui/src/view/tab.rs:2669`、`crates/tui/src/view/tab/schedule.rs:181–307,554`。予約編集で保存と改行を区別する例は、Ctrl+Enterの専用の入力表現に依存せず複数行を扱う設計の参考になる。予約固有の編集世代・貼り付け上限はこの画面で確認した現行挙動であり、質問用の要件はF7の制約から決める。

## 影響範囲

- フォームの定義、回答、結果を共有する `sodashitsu-protocol`、ペイン内 `sodactl ask`、サーバーの質問とWebSocket、Vueの定義・回答変換・表示。現行の型にない初期値と補足入力を扱うには、これらの生成・検証・表示をそろえる必要がある。（F2–F5、F7）
- 通常TUIの接続、質問の一覧と本文、フォームの表示状態、キー分類、描画と入力の所有。メディアと成果物への登録はブラウザーの現在の導線に影響する。（F1、F5、F6、F8）

## 実現性 / リスク

- 6形式の定義とサーバー検証は現行Rustにある。画面間で同じ検証を使えるが、端末で読む範囲と添付用の範囲を画面登録で区別する必要がある。現在の `Full` を端末へそのまま割り当てると、添付への経路も端末の対応として扱われる。（F3–F6）
- 回答済みか不明な場合は、固定TypeScriptの失敗後に再試行可能な画面挙動をそのまま適用できない。現行要件が区別する検証失敗、競合・失効、送信後の結果不明を画面と通信で扱う必要がある。（F5、F6、AC4、AC5）
- 独立した確定と改行、UTF-8の編集とセル幅の描画、長いフォームの移動を同時に成立させる必要がある。既存の予約編集はUTF-8の文字境界を移動する例であり、質問固有の表示幅や結合文字の要件は実端末で照合する。（F7、F8、AC6、AC-I2、AC-I3）
- 静的なソース確認で、`crates/tui/src/connection.rs:49,56` の `pane_transfer`・`workspace_management` モジュール宣言にLinuxの `cfg` がなく、同ファイルの `local_json_post` はLinux用。`pane_transfer` が使う `pane_arrangement::valid_screen` 側もLinux用のモジュールにある。Windows/macOSでのコンパイルや実機実行はこの調査で行っていない。根拠は `crates/tui/src/connection.rs:44–56,317–318` と各モジュールの呼び出し。

## 実装アンカー

- A1。`crates/protocol/src/pane_question.rs:192,373,544,600` の `RawForm`、`Question::valid`、`Form::{terminal_single_choice,check_answers}`。共有する表示可能範囲、初期値と回答の検証、結果を確認する起点。
- A2。`crates/server/src/runtime/questions.rs:103,246,437,548` の `ScreenKind`、`Broker::open`、`Screen::{same_question,respond}`。`crates/server/src/runtime/ws/questions.rs:46,98,147` の回答引数と登録、本文の公開を合わせて見る。
- A3。`crates/tui/src/connection/tab/questions.rs:117,146,187,246` の `Questions::{progress,respond,reply,accept_question}`。`crates/tui/src/connection/tab.rs:816,832,1346` に有効化と送信、初期登録順がある。
- A4。`crates/tui/src/view/tab/questions.rs:29,85` の `QuestionView::frame` と `wrap`、`crates/tui/src/view/tab.rs:2561,2581,2652,2669` のオーバーレイ、`crates/tui/src/input.rs:673,779` と `crates/tui/src/interactive.rs:1168` の入力境界。複数行編集の既存例は `crates/tui/src/view/tab/schedule.rs:181–307` の `ScheduleView::key`。
- A5。`crates/sodactl/src/pane_question.rs:69,159`、`web/src/pane-questions.ts:183,255,363,377,398`、`web/src/components/{PaneQuestions,PaneQuestionChoices}.vue`。定義を入力し、既定値と表示条件のある回答を組み立て、CLIに結果を返す経路。
- A6。`crates/tui/src/view.rs:150–179,270–274` と `crates/tui/src/view/tab/machine.rs:120` の起動・接続先選択、`crates/tui/src/connection.rs:49,56,317–318` のLinux宣言と利用箇所。

## 実装時の注意

- 質問が有効かを表示だけで決めず、毎回の結果は登録、質問ID、run、接続の照合を通す。現在の `respond` は質問の更新待ちと通信中を明示的に扱う。初回登録と投影の順序にも既存の入力試験上の意味がある。（A2–A4）
- 端末の既存1〜9の単純選択と、複数形式での改行・確定は区別する。キー分類の変更は描画前、別画面からの復帰、貼り付け経路を含めて見る。スケジュール用の16 KiB貼り付け上限と単純なタブラベル入力は、質問の定義・回答の上限とは別の利用経路に属する。（F7、F8、A4）
- 追加フィールドは現行Rust APIの利用者向け機能として扱う。Node版の旧wireを読む分岐、旧型の救済、JSのオブジェクトや緩い変換に由来する挙動を持ち込まない。補足を含む回答の合計を現行上限で検査し、詳細はWS要求とCLI結果の実際のシリアライズ長で確かめる。（F7、F9） [親workの要件](../20261115-native-sodashitsu/requirements.md)

## design への申し送り

- テキストと添付付きフォームの適切な画面登録を保ち、単純選択、6形式、ブラウザーの互換範囲をそれぞれ検証できる契約を決める。コード、候補グループ、見た目の補助指定は、端末で使う情報とブラウザーで使う表現を決める。（F1、F3、F5）
- 初期値、「その他」・任意コメント・備考の入力、許可条件、回答表現、サーバー検証を共有契約で決める。単純質問を維持するため、追加の補足欄を表示する既定条件は現行Rustに合わせて定める。既定値や回答の判定が端末とブラウザーでそろうよう、両方の型と表示を設計対象に含める。（F2–F4、F7、AC7、AC8）
- 複数形式では、固定版の欄・候補の移動と取消を手掛かりにし、改行と確実に区別できる確定キーを通常端末の入力で選ぶ。現行単純質問のキー操作と、描画後の新しい入力だけを使う境界を維持する。非表示になった欄、入力エラー、再描画それぞれのフォーカスを決める。（F8、操作パターンの比較）
- 受け入れ対象は通常のローカルLinux TUI。接続先を切り替えたときの旧質問の失効を検証する。固定ペイン・タブおよびSSHの追加の質問対応は今回の変更範囲外とする。Linux専用宣言2か所はTUI接続の変更時に整合を取り、他OSの検証記録とは区別する。（F6、A6）
