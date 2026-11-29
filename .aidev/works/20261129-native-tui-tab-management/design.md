# 仕様 · 通常 TUI のタブ管理

## 概要と範囲

Linux ローカルの通常 `soda` と `soda --state-dir ABS` に、同一ワークスペースのタブ追加・表示中タブの改名・表示中タブの終了をつなぐ。通常入力、操作画面、更新待ち、描画と ACK 待ちを区別する。サーバーは表示対象の照合から既存の構成編集までを同じ actor で順序付ける。

## 依拠する既存の事実

- `crates/protocol/src/local_tui.rs::TabFocus` と `crates/server/src/runtime/http.rs::{local_terminal_router,edit_displayed_terminal_tab,receive_body}` が、private Linux local listener、session、Origin、接続 grant、表示 proof と既定 8 KiB の本文上限を扱う。HTTP admission のエラーレスポンス処理は型の付いた例外だけを再構築する。`runtime/http/dropped_file.rs::sanitize` がその例。
- `crates/server/src/runtime/panes/hub.rs::edit_displayed_terminal_tab` は構成の digest と zoom 可視範囲の稼働 run を照合する。`crates/domain/src/lib.rs::terminal_layout_digest` に名称は入らない。`crates/domain/src/operations.rs::{SessionDocument::plan,remove_tab,repair_focus}` が UUID、追加時の focus、全 pane の終了対象、終了後の構成を決める。`crates/domain/src/{lib.rs,validate.rs}` が 16 KiB の文字列上限、NUL、全体の pane 上限 64 を検査する。
- `crates/server/src/runtime/panes/topology.rs::{State::plan_edit,State::apply_change_report,State::apply_change_inner}` がアプリ所有境界、起動、保存、公開、対象 run の停止を扱う。`apply_change_inner` は停止を依頼した後に Busy 等で返り得る。結果コードだけから副作用の有無は決まらない。
- `crates/tui/src/connection/tab.rs::{TabSelection,TabConnection::focus_request,TabConnection::verify_restore,Endpoint::read_selection_state}` から現在の構成・選択・実行を読める。`focus_request` は停止タブの初期 focus に空の run proof を作れる。現在の label は接続に保持されない。
- `crates/tui/src/view/tab.rs::{is_boundary,handle_batch_action,suspend_for_switch,display_tab,finish_switch,resume_input}` が同じ読み取りバッチの境界と描画後の入力再開を扱う。`view/tab/agent_fork/branch.rs::Draft` の文字境界の編集と `screen.rs::{pane_text,clear_and_heading}` の文字表示を参照する。キー割り当てと確認方法の調査根拠は research の F8〜F10 にある。[調査](research.md)

## 通信とサーバー処理

`POST /api/v1/terminal/manage-tab` を `local_terminal_router` に登録する。既存 private transport の session、Origin、`soda-connection-id`、`Content-Type: application/json` を使い、public router・機器中継からは到達できないようにする。`crates/protocol/src/local_tui.rs` に `MANAGE_TAB_PATH`、`MANAGE_TAB_BODY_BYTES`、`TabManagementRequest`、`TabManagementAction`、`TabManagementReply`、`TabManagementResult`、`TabManagementFocus`、`TabManagementRejection` を置く。要求は次の厳密な JSON 形とする。

| 要求 | `action` | 成功時の `result` |
| --- | --- | --- |
| 追加 | `{"op":"add"}` | `{"op":"added","tab_id":UUID,"layout_digest":[…],"selected":{"pane_id":UUID,"run_id":UUID}}` |
| 改名 | `{"op":"rename","label":String}` | `{"op":"renamed"}` |
| 終了 | `{"op":"close","expected_pane_ids":[UUID,…]}` | `{"op":"closed","was_focused":Bool,"focus":Focus|null}` |

要求の外形は `{"focus":TabFocus,"action":Action}`。`Focus` は `workspace_id`、`tab_id`、`pane_id` の UUID を持つ公開後の focus で、既存 `TabFocus` の表示 proof とは別の型とする。成功の外形は HTTP 200 の `{"status":"ok","result":Result}`。確定した拒否は `{"status":"rejected","code":Code}` とし、`invalid_input` は 400、`unauthorized` は 401、`target_changed` は 409、受付前の `busy` は 429、`spawn_failed` は 503 とする。受付後の結果不明は HTTP 503 の `{"status":"outcome_unknown"}`。既存の sanitizer パターンを使い、この経路の型付きエラー本体だけを HTTP admission で再構築する。厳密な型、HTTP status、期待した操作種別を照合し、未知項目・欠落・不正 UUID・不正な outcome を成功扱いしない。既存 Focus/Zoom/Split の要求と応答は現行どおり。

handler 前の共通 middleware が返す汎用 401/403 は認証・Origin 拒否、413 は本文上限、504 は本文受信 timeout として扱う。actor 内でも編集適用前の grant 検査は型付き rejected/unauthorized（401）を返せる。結果分類の境界は actor のメッセージ受付ではなく編集適用への進入とする。適用後の失敗は原則として grant 失効を含め outcome_unknown（503）に変換し、汎用 401/403/413/504 や型付き rejected に戻さない。唯一の例外は、下記の起動拒否で既存のエラー形と rollback 完了から副作用が残らないと確定した spawn_failed（型付き rejected/503）である。終了の適用後エラーに例外はない。本文で印が付かない 503、通信側の timeout、成功型と status の不一致は結果不明とする。

新経路の受信本文とクライアントの送信本文は 128 KiB まで。16 KiB の label が JSON で最大約 96 KiB、UUID 2 個を含む run 行が最大 64 件で約 7 KiB、全 pane ID が最大 64 件で約 2.5 KiB となるため、構造とエスケープを含めて収まる。`receive_body` の既存の上限分岐は該当 path と POST の一致で適用する。操作 route 自体は private のみで登録する。label は `MAX_TEXT_BYTES` 以下の UTF-8、NUL 禁止、空欄許可。run と pane のリストは `MAX_PANES` 以下で nil/重複を拒否し、終了の集合には最少 1 件を要求する。waiting notice proof は新三操作で拒否する。

actor が grant、workspace/tab、表示対象の digest、可視 run 群、選択 pane を照合する。新三操作では準備済みの停止タブからも操作できる。空の run 群は現在の可視 run が空で、pane が `zoomed_pane_id.unwrap_or(focused_pane_id)` と一致するときだけ受ける。稼働中は既存の選択 pane の run 証明を使い、Zoom/Split には従来の非空条件を適用する。終了は確認時の非表示・アプリを含む全 pane の完全集合を `Edit::CloseTab.expected_pane_ids` に渡す。可視 run proof の照合と全 pane の集合照合は別の条件とする。

- 追加は選択 pane の保存 shell と、workspace の `project_dir` または選択 pane の保存 cwd を使う。選択 pane が端末設定を持たなければ拒否する。既存 `Edit::AddTab` を実行し、actor 内で公開された新タブの ID・digest と新 pane の run を組み立てる。名称は既存の既定の空ラベルで始める。
- 改名は `Edit::RenameTab` へ label を渡す。空 label は UUID 見出しに戻り、保存値の前後の空白を勝手に除去しない。
- 終了は `Edit::CloseTab` を実行する。結果の `was_focused` は処理直前に document の focus が閉じるタブを指していたか、`focus` は処理後の同じ actor 内の公開済み document から得る。最後の tab を閉じたときの workspace 削除と focus 修復は domain が行う。

認証・入力・古い対象・操作保護・定員など、処理開始前に確定した拒否を該当コードで返す。既存 topology の編集計画と適用報告を使い、起動拒否は既存のエラー形と rollback の完了から副作用が残らないことを確定できる場合に `spawn_failed` として示す。`apply_change_report` に保存の publication がない場合も、実行を停止した可能性がある。終了は計画を通過して適用に入った後のエラーをすべて結果不明にする。公開と保存の見え方が分かれた場合、内部の応答作成失敗、編集後の grant 再検査失敗も結果不明とする。保存・起動・回収の処理は現行 topology が所有する。

## 操作画面と入力

| キー | 動作 |
| --- | --- |
| `Ctrl+B c` | 既定設定で追加する。更新と表示の準備が済んだら新タブで入力できる。 |
| `Ctrl+B ,` | 現在の名前を初期値とする改名欄を開く。矢印・Home/End・Backspace/Delete・Ctrl+U で編集し、Enter で確定、Escape または Ctrl+C で取消。 |
| `Ctrl+B &` | タブ名と短い UUID、終了対象の端末数、最後のタブなら workspace も閉じることを示す。単独の `y` で確定、`n`・Escape・Ctrl+C で取消。Enter、貼り付け、マウスでは確定しない。 |

通常の機器選択機能を持つ画面でも、接続先が local のときだけ新三操作を許可する。遠隔と明示タブ指定では「ローカルの通常 soda で利用できます」を示し、要求を送らない。個別ペイン表示の導線はこの work の範囲外。停止タブは準備済み画面でローカル操作キーを受ける。既存の停止表示・タブ移動と通常入力のない状態を保つ。ほかの overlay から新三操作を重ねて開始しない。

改名は表示している接続の label を初期値とし、UTF-8 の文字境界でカーソルと編集範囲を保つ。通常入力は既存のキー解析を利用し、改名欄の貼り付けは UTF-8 の一単位として受ける。`input.rs::Paste::push` の既存の一回 8 KiB 上限を使い、複数回の貼り付けやキー編集で合計 `MAX_TEXT_BYTES` まで入力できる。読めない UTF-8、NUL、上限超過は貼り付け全体を拒否し、末尾の部分文字を残さない。改行・その他の制御文字を通常のテキスト入力として実行せず、既存 label に保存済みの制御文字がある場合も表示経路で無害化する。見出し・確認・draft の描画には既存のセル幅と制御文字のフィルターを使う。

構成・run 証明と全 pane 集合は操作開始時に固定する。overlay 中に別の構成や run への差し替わりを受け取れば古い操作を破棄する。サーバーまでの間に競合した場合は actor の検査が拒否する。確認前の取消では更新を送らない。送信後は更新待ちを示し、キーで受付済みの処理を取り消した扱いにしない。

開始・確定・取消は `Action` の同じ read batch の境界に含める。境界に達したバッチの後続キー、貼り付け、マウスを通常入力や別操作に転送しない。開く前に既存の保留入力を落とし、改名欄では編集中のイベントだけを消費し、終了欄では貼り付けの中身を確認キーとして解釈しない。更新待ち・切替中は既存の停止手順で端末入力と画像貼り付けを閉じる。最新画面の描画と ACK、TTY の保留入力処理が済んだとき `resume_input` で通常入力を再開する。

## 現在の構成の読込みと復帰

label と全 pane ID は、最初の管理 WS snapshot から接続 metadata として保持する。label は `TabSelection` の幾何・対象比較に含めない。`state_changed` の label 単独更新は metadata を更新し、独立した metadata 更新イベントで見出しを再描画する。見出しは名前と短い tab UUID を示し、空のときは現在の UUID 表記を使う。構成や対象実行の変更は既存の照合を通す。

更新は一度だけ送信する。現在の操作と接続 epoch を保持し、機器・対象・操作境界が変わった側へ遅い応答を適用しない。Known success でも最新管理 WS の構成を取得し、承認待ち中の別クライアントの選択を上書きする focus 保存を発行しない。

- **追加成功**。同じ workspace・新 tab ID・digest・新 pane/run が現物と一致し、そのタブが現時点の focus であることを管理 snapshot から確認して表示する。追加が設定した focus を再度保存しない。表示した新タブに限り、追加前の復帰情報 `TabRestore` を保持する。閉じて戻るまでの改名では保持し、手動切替・別機器・別操作の復帰で使い回さない。
- **改名成功**。現在の表示の metadata を管理通知または最新 snapshot で更新する。同一構成・同一 run なら同じ入力先に戻る。変更中は描画と ACK を経て入力を再開する。
- **終了成功**。終了対象の消失を最新 snapshot で確認する。追加した子から戻る場合、閉じた時点でその子が focus にあり、最新 focus が終了結果の focus と一致し、同じ workspace に保持した元の実行があるなら既存 `TabRestore` の照合で元へ戻る。同じ条件で元が停止タブなら既存の navigation-only 表示を使う。復帰候補がなければ同じ workspace の現在タブを使う。別クライアントに focus が移っていたら最新の選択を尊重する。元の UUID は残っていても元の run が消失したときは、その pane の代替 run を同一実行として扱わず、端末を自動解禁しない。
- **workspace の消失**。最新 snapshot の focus または残存 workspace の選択画面を利用する。残存 workspace が空なら外側端末を正常に復元し、「最後のタブを閉じました」と示して終了する。通常起動処理をこの経路から呼び直さず、置き換えの workspace/tab/run を作らない。
- **拒否・結果不明・表示不能**。送信前に確定した失敗と actor の明示的な拒否は理由を示す。送信後の transport 切断・timeout、内容不明な HTTP/応答、actor の受付後不明は自動再送せず「結果不明。現在のタブを確認してください」と表示する。安全な元の実行を最新構成で照合できれば戻り、消えていれば現在の選択情報を表示するか、端末へ安全に戻って理由を示す。成功応答後に接続先だけ開けない場合は、更新成功と表示失敗を別々に示す。いずれも代替 run に保留入力を送らない。

## 作業境界と検証

| タスク | 差分所有と検証 |
| --- | --- |
| T1 · protocol と server | `crates/protocol/src/local_tui.rs`、`crates/server/src/runtime/{http.rs,panes/mod.rs,panes/hub.rs,bridge/local_tui/tests.rs}`。HTTP 形、private 限定、最大 label、証明の拒否、終了対象の全 pane 集合、編集後 grant 失敗と部分副作用の分類を検証する。状態・所有・通信の独立 taskcheck を掛ける。 |
| T2 · 通常 TUI | `crates/tui/src/{input.rs,interactive.rs,navigation.rs,connection.rs,connection/tab.rs,view.rs,view/tab.rs,view/tab/}` の対象箇所。キー、表示、draft、入力の境界、接続と復帰を結線する。UTF-8、停止タブ・固定タブ・remote、バッチと結果不明の分岐を検証し、独立 taskcheck を掛ける。 |
| T3 · 実 PTY fixture | `scripts/smoke_terminal_tab_management.py` に通常起動・実外側 TTY の隔離 fixture を置く。`scripts/smoke_terminal_tab_navigation.py`、初回 ACK の readiness、`web/scripts/observe-tui.mjs` の完成フレーム観測を使う。再起動の保存確認と、元の同一 run への復帰は別シナリオで検証する。確定前の取消、古い対象、遅延・切断、停止タブの動作を T1/T2 の決定論的テストと合わせて確認する。fixture の点検は全体 cross と独立最終レビューで行う。 |

作業は既存の protocol → private HTTP → actor → domain/persist の責務を保ち、既存 TUI の表示・入力保留を拡張する。新しい常駐処理、共有境界、永続スキーマを導入せず、型と競合の扱いをこの設計でタスクへ直接分けられるため architecture 工程は省略する。親と進捗台帳へ記録するのはローカル通常 TUI のタブ追加・改名・終了の受入範囲。残る workspace/pane 編集や遠隔での更新をまとめて完了扱いにしない。

## 受け入れ基準との対応

- AC1: private fixture の元 workspace/tab/pane/run と `Ctrl+B c` を入力し、成功応答・管理 snapshot の新 UUID、新タブの完成フレームと一意の PTY コマンド応答を観測する。
- AC2: 外側 TTY の UTF-8 キー・貼り付けで改名を二度行い、`state_changed` と見出しに反映されることを確認する。隔離済み state を同じ通常起動で再度開き、管理 snapshot の保存名と UUID を照合する。
- AC3: `Ctrl+B &` と `y` を外側 TTY から入力する。管理 snapshot と子 run の終了を確認し、追加前に保存した元の pane/run と復帰後の PTY 応答を突き合わせる。
- AC4: 外側 TTY の Escape または `n` で取消し、構成と run を観測する。確認を開いてから別の管理接続で対象の削除や pane 構成を変更し、確認時の proof と対象 UUID、更新要求数、現在画面を照合する。
- AC5: 隔離 fixture の起動拒否、accept 後の応答遮断、結果を待つ間の対象変更、actor の grant 失効を入力する。一度の送信、確定拒否と結果不明の案内、現在状態の読込み、入力解禁前の実行照合を確認する。
- AC6: 既存キーでタブ移動・ズーム・分割・停止タブ表示を操作する。機器選択 fixture の遠隔接続と `--tab UUID` で新キーを入力し、案内と更新送信なし、既存の遠隔タブ選択を確認する。
- AC-I1: 外側 TTY で開くキーと Escape を送り、改名欄と終了確認の対象、未確定の名前が再開時に破棄されることを完成フレームで見る。
- AC-I2: TTY 入力から改名の Enter、終了確認の Enter・貼り付け・`y`・取消をそれぞれ送り、明示確定のときだけ要求と状態変更が生じることを観測する。
- AC-I3: 実外側 TTY のキーだけで追加から終了・元の端末への復帰まで通し、子と元の PTY の応答を確認する。
- AC-I4: 操作画面入力と通常入力を外側 TTY から順に送る。管理接続の ACK 前は入力先を解禁せず、描画と ACK 後に照合した実行だけが受けることを観測する。
- AC-I5: キー・貼り付け・マウスを開始、確定、取消と同じ read batch に入れ、バッチ境界のテストと PTY 出力から漏れを検査する。更新中の保留キーと、復帰後にあらためて入力したキーも区別する。
