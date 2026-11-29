# 仕様：通常TUIで選択したペインを改名・終了する

## 概要

通常TUIで `prefix+P` を押して現在のペインを改名・消去し、`prefix+x` から単独の `y` で終了する。終了後は既存の実行を確認して再描画し、外側端末からの新しい入力を受け付ける。確認時と違う対象への変更や復帰を防ぐため、サーバーの pane actor が更新前の状態と意図した終了後の状態を証明する。

## 設計方針と対象範囲

- 既存の private Linux TUI bridge と pane actor を使う。専用操作を `crates/protocol/src/local_tui.rs`、`crates/server/src/runtime/{http.rs,http/pane_management.rs,panes/{mod,hub,pane_management}.rs}` に追加し、domain の `RenamePane` / `ClosePane` と `plan_edit` / `apply_change_report` を使う。
- `crates/tui/src/{input,interactive,view}.rs` と `view/tab{.rs,/pane_management.rs}` で入力・表示を結線し、`connection/{tab,pane_management}.rs` で対象照合と応答分類を行う。既存の編集 draft、Return、投影、入力ACKを利用する。
- 関連する既存tab/workspace管理の504誤分類と、workspace contextに汎用8 KiB上限を使う不整合をTUIタスクで最小修正する（research F17）。通常statusの8 KiB上限は維持し、上限指定付きbody読取りhelperをpane/workspaceの128 KiBだけに使う。
- `docs/tui.md` と隔離fixtureで操作と検証を揃える。入替え、比率、別tab/workspaceへの移動、遠隔・明示固定scopeでの管理は今回の受け入れ範囲の外に置く。

## 依拠する既存の事実

- 入力・ラベルの参照は research F1–F5。Rust `input.rs` の prefix match で `P/x` が空いている。既存の `tab_management/draft.rs::Draft` は UTF-8 境界で編集し、入力された制御文字と上限超過を拒否する。
- 保存と親削除は F6–F7。 `crates/domain/src/operations.rs::{Edit::RenamePane,Edit::ClosePane,remove_tab,repair_focus}` はnullable名、一枚の葉の削除、zoom解除、最後のtab/workspace削除を持つ。消えたworkspaceへのglobal focusはNoneになり得る。 `crates/server/src/runtime/panes/topology.rs::{plan_edit,protected,apply_change_report}` はapp/view保護、停止・回収、保存と公開を所有する。
- 対象検証は F8–F9。 `panes/tab_management.rs::validate_management_focus` はlayoutと可視run集合を比較し、非空なら選択paneのrunを必要とする。空集合ではzoomまたは保存済みtab内focusのpaneを受け付ける。 `panes/workspace_management.rs::prepare_workspace` は親構成・slot・global focusを含む照合の先例。 `runtime/panes/mod.rs::call` と `hub.rs::job` の認証済みactorキューを使う。
- 表示と復帰は F10–F13。 `connection/tab.rs::{TabSelection,TabRestore,verify_restore_parts,open_tab,receive}` の復帰証明は可視runを保持し、接続し直すだけでrunは更新され得る。 `view/tab.rs::{display_tab,focus_direction,resume_input,pane_heading_text}` で管理対象は通常の選択、方向操作は稼働pane（F16）、PTY入力再開は描画とACKに依存する。 `view/tab/{tab_management,workspace_management}.rs::Return` は子scopeに紐付く。単一paneの `view.rs::{Controls::handle_outer,paint}` にも案内の結線が要る。
- `connection/tab.rs::TabConnection::management_snapshot_focus` はstate由来のglobal focusを返す。同ファイルの `Endpoint::read_tab_state` は認証済みWSのwelcomeと `state_read` から `(socket, connection_id, document)` を返し、Targetを要求しない。
- `runtime/http.rs::{receive_body,bounded_body}` は本文受信とhandler待ちの両方で504を返し得る。更新の504は受付前と断定できない。 `crates/domain/src/{lib,validate}.rs` は64 paneと16 KiBのテキスト上限を持ち、 `connection.rs::bounded_body` の通常status上限は8 KiB。
- 結合試験の再利用範囲は F14、進捗の定義は F15。一次照合の記録は `research.md`。

## インターフェース / データ構造

`POST /api/v1/terminal/manage-pane` を `local_terminal_router` にのみ登録する。既存のOrigin/Host/sessionと `soda-connection-id` の接続grantを使う。JSON要求と応答の各上限は128 KiB。要求は `receive_body` で制限し、応答は専用上限で受信する。既存の汎用status上限は維持する。

```text
PaneManagementRequest
  { focus: TabFocus, action: { op: "inspect", intent: "rename" | "close", origins: OriginHints|null } }
  { focus: TabFocus, action: { op: "rename", digest: Digest, label: string | null } }
  { focus: TabFocus, action: { op: "close", digest: Digest, origins: OriginHints } }
  { action: { op: "verify", witness: Witness, label: LabelCheck } }

PaneManagementReply
  { status: "ok", result: { op: "context", target: Focus, label: string | null,
                           digest: Digest, before: Witness, close: ClosePlan|null } }
  { status: "ok", result: { op: "renamed", target: Focus, label: string | null, after: Witness } }
  { status: "ok", result: { op: "closed", target: Focus, close: ClosePlan } }
  { status: "ok", result: { op: "verified" } }
  { status: "rejected", code: "invalid_input" | "unauthorized" | "target_changed" | "busy" }
  { status: "outcome_unknown" }
```

- `Focus` は既存 `TabManagementFocus`。 `Digest=[u8;32]`。 `Origin={workspace_id, tab_id, layout_digest, runs: DisplayedRun[], selected_pane_id}` は子に対応する既存Returnの `TabRestore` から作る。 `selected_pane_id` は稼働時は保存済みactive、空run時は保存済みselectionから確かめられる表示上のfocusとする。 `OriginHints={tab: ReturnHint, workspace: ReturnHint}` の両欄をcloseのinspectと更新で必須とし、renameのinspectはnull。各欄はタグ付き `{kind:"none"}`（対応する子のReturnなし）、`{kind:"blocked"}`（対応するReturnはあるが証明を組み立てられない）、`{kind:"proof", origin: Origin}`。
- `Witness={source: Focus, destination: TabProof|null, global_focus: Focus|null, workspace_count: usize, observed_scope_ids: Uuid[], observed_digest: Digest}`。 `TabProof={workspace_id, tab_id, layout_digest, selected_pane_id, runs: DisplayedRun[]}`。 `runs` は証明先の可視稼働集合。 `before.source`、全結果の `target` および更新後の `Witness.source` は全て要求のworkspace/tab/paneと一致し、 `before.destination` は要求と同じ元tab/layout/選択pane/可視runを表す。 `observed_scope_ids` はsource workspaceとcloseの行き先workspaceを昇順・重複無しで持つ。before/afterの双方で同じ集合を使う。全terminalの元run（非可視含む）と稼働有無は `observed_digest` に束縛する。空配列は停止状態の表示に使う。
- `ClosePlan={impact, after: Witness}`。 `impact` は `pane`、`tab`、`workspace`、`last_workspace` の最大の削除範囲。 `destination:null` は復帰先なし。 `last_workspace` ではnullと空のworkspace ID集合を照合して自然終了する。その他のimpactでnullなら対象消失・計画済みの残存workspace ID集合（非空）と全指定scopeを照合して、安全終了を案内する。確認画面にも終了理由を出す。
- `LabelCheck` は対応する状態を指定するタグ付き `{"op":"equals","value":string|null}` または `{"op":"absent"}`。後者は対象paneの消失を要求する。 `verify` は接続先と指定された期待状態を照合する読み取り専用操作。
- workspace等のID集合はUUIDの16byte値の昇順、terminal slotおよびTabProof.runsはpane_idの16byte値の昇順に正規化して比較・hash化する（run_id順にはしない）。既存TabFocus.runsの入力順自体は意味にせず、同じ集合を正規化して照合する。
- 全レコードは余分なfieldを拒否し、上の `|null` のfieldは存在を必須とし、値が無い場合は明示nullを要求する。UUID nil、重複pane/run、上限超過、action/resultの不一致、矛盾するtarget・impact・destinationを拒否する。既存の `TabFocus` を使う箇所は `waiting_notice_id` 禁止。 `rename.label` はTUIでtrimして空ならnull。actorは非nullの生入力に対して16 KiB超・NUL・制御文字を先に拒否し、それからtrimして空ならnullにする。既存保存名の読取りと `LabelCheck.equals` はdomainの許容範囲で扱い、VTに出すときは無害化する。

## 振る舞いの詳細

### 対象とactorの証明

1. 局所の通常workspace-tabで投影がsettleし、入力が実行中でなければ、画面の選択pane UUID、接続世代、可視run集合、layout、global focusを採取する。稼働paneはViewerのactive、全可視terminal停止時は画面で識別できるzoom/保存focusのterminal paneを対象とする。停止paneを指す入力対象が成立していない画面では管理を開始せず理由を出す。app paneは不可。既存の方向選択と巡回選択を使う。
2. actorはgrantと `validate_management_focus`、対象のterminal種別を検証し、同じactor処理で選択workspaceおよび候補の復帰先workspaceの構成、各terminal slotの元run idとactive状態、workspaceのID集合、global focus（None含む）を採取する。slotは既存 `refresh` で確認し、消えたslot/失敗を停止と読み替えない。可視runを再比較して採取時の変化も拒否する。TUIはcontextのbefore.global_focusを開始時に描画していた状態のglobal focusと比較する。ローカルの選択paneは保存focusと一致しないことがあり、更新対象は終始要求の選択paneとする。
3. `inspect(close)` では `plan_edit(ClosePane)` を当て、保護判定、実際のremoved、計画済みlayout/zoom/tab内focus/global focusと親の消失を得る。 `after` は計画後の構成に、**採取済みの元slotだけ**を対応付けて作る。対象の元slotは除き、生き残る非可視runも保持する。 `before` とcloseの `after` は同じactor採取から作る。 `inspect(rename)` はbeforeのみ返す。
4. hashは版別のdomain separatorと決定的JSONを使う。 `observed_digest` は `observed_scope_ids` が指定するworkspace（消失ならIDと不在）、workspace ID集合、global focus、ID順のterminal slot/run/activeを含める。 `verify` は指定集合の構成を再読し、件数とdigestの一致を検証する。レイアウト・zoom・tab内focusと親の全構成を含め、時刻やdocument revisionを含めない。source paneの明示名だけはhash入力でnullに置き、 `LabelCheck` で別に照合する。更新の `digest` はbefore、旧明示名、要求intentと表示対象、closeの両origin hintと計画結果を含めて別に計算する。
5. 更新時に同じ採取と計画を繰り返し、digestが一致してgrantが有効なときに一回だけ `apply_change_report` に渡す。renameは `Edit::RenamePane`、closeは `Edit::ClosePane` を使い、追加資源ゼロ・closeのremovedが対象一枚であることを確認する。受付済み処理と永続化はactorが完結させる。成功時は同じactor内で反映後の状態を再照合して計画済み証明を返す。適用後に別runを採取して期待値を作り直すことはしない。

### 終了後の行き先とReturn

- 同じtabが残る場合は、計画後のzoom・tab内focus・layout順から端末を一つ決める。計画上のfocused terminalが稼働していれば優先し、ほかに稼働terminalがあれば最初の可視稼働terminalにする。全可視terminal停止なら表示上の対象を指定し入力無しで表示する。terminalが一枚も残らずapp paneだけの場合は候補を作らずdestination:nullとし、非最終の対象消失・計画済み残存状態を照合して安全終了する。選択名・UUIDを描画し、追加のfocus保存は発行しない。
- tabが消えworkspaceが残るとき、対応する `tab_return` があればそれを優先。workspaceが消えるときは対応する `workspace_return` を優先する。元のReturnのscope/layout/active/run集合とactorの変更前の状態を照合し、元run証明を保つ。選ばれたhintがblocked、またはproofが古ければ復帰先無しとして予告する。選ばれたhintがnoneの場合は、残る同workspaceの計画済みactive tab、または計画後のglobal focusが指すtabを候補にし、同じように変更前のrunから証明する。根拠が無ければ終了する。
- `tab_return` は同じ子tabに残る間、 `workspace_return` は同じ子workspaceに残る間だけ保持する。rename、取消、同じ子scopeでの一枚削除と再描画では元証明を保持。親消失で使った証明は消費し、子scopeから外れた証明は `display_tab` の既存規則で破棄する。Return復帰に伴うglobal focusの期待値は変更計画から取り、Returnの表示先と同一とは仮定しない。

### キー、描画、復帰

1. 通常scopeの `P/x` はenabled時だけread境界とし、開始chordを含むreadの後続操作、保留入力、マウス、未完了貼り付けを隔離する。遠隔・固定tab・固定paneはpane操作不可の優先noticeを表示し、このchordだけを消費する。固定paneのControlsと通常/固定tabのbatch両経路で同readの通常入力を順序通り処理する。
2. 操作開始からinspect・確認画面描画・更新・照合・再描画まで通常入力キューを止める。操作画面に入る前に投影を一時停止し、直前のlayout/接続世代/入力対象を確認する。最初の行に短UUIDと操作を置き、明示名（未設定なら状態付きの既定表示）とclose impactを表示する。renameはdraftを現明示名または空で初期化し、Enterで送る。Escape/Ctrl+Cで取消。closeは確認画面が描画済みの別readから、単独でデコードされた物理キー `y` のみ。複数トークン、Enter、貼り付け、マウスを確定に使わず、`n`/Escape/Ctrl+Cは取消。確定以後のキーは管理画面・端末の双方に再利用しない。
3. 確定前の構成/接続変更は取消し、確定後は自分の `state_changed` で直ちに中断せず結果と照合する。元接続の更新結果を待たずに別paneを開くことはしない。inspectでcontextを得る前の失敗はbeforeを捏造せず、保持する旧TabRestoreと元接続の同run/権限を再検証できる場合だけ取消復帰し、その他は安全終了する。復帰照合は下表の組を使う。応答不明は更新を再送せず、照合に成功しても不明の案内を残す。close不明をbeforeで復帰すると遅い更新と競合し得る。
4. 照合は元UIからの `TabRestore` またはactorの予定済み `TabProof` を使い、最新 `state_read`、再接続した候補のscope/layout/可視run/選択、grant付きの `verify` で比較する。候補接続で知ったrunを期待値に代入しない。 `verify` は状態とslotをactorで読み直し、global focusと全指定scope、停止を含むrun証明を確認する。候補が無いときは `Endpoint::read_tab_state` の認証済みWSを保持したまま、そのconnection IDで `verify` を送り、上記のimpact別の状態を確認する。元scopeの取消は元の描画済みTargetと権限を再検証する。
5. 候補へ移る間も入力を閉じたまま描画し、投影の確認・ACKを完了する。`Viewer` にこの操作中だけの `pane_management_pending` を置き、`resume_input` の早期returnで既存のredraw/display_tab/finish_switchからも入力を開けないようにする（既存 `machine_pending` と同じ局所gate、通常はfalse）。復帰直前に候補の接続世代とactor証明を確認し、処理中に受信した状態変更で照合が崩れたら入力を開かない。contextを取得できた経路は、最後のverifyが成功したときだけgateを解除してresume_inputを呼ぶ。context前の取消/失敗で更新要求を一度も送っていない場合だけは例外とし、開始時の旧TabRestore、最新state_readと候補接続の同scope/layout/可視run/選択、開始時global focusとの一致、元Targetの投影とACKを全て再確認してからgateを解除する。この例外条件を一つでも証明できなければ安全終了する。失敗/期限/終了の経路では未照合のまま解除せず安全終了する。 `resume_input` のTarget/ACK検査と実際の送信のrun束縛を維持する。TTY側の復帰時点以前の保留byteを `pending_input` で区切って破棄し、ブラケット貼り付けがreadを跨ぐ場合も終端まで捨てる。停止の空runは入力無しのナビゲーションへ戻す。証明不能なら現在のworkspace/tab/paneの識別子、または読めなかった旨を表示し、通常の終了経路で外側TTYを復元する。最終workspaceの確認済み消失では自然終了する。
6. `TabConnection` は `state_read` と `state_changed` からpane UUID→明示名（nullable）を読み、 `pane_heading_text` に渡す。 `MetadataChanged` で再描画し、同一通知でwaiting/projectメタデータも変わった場合はpaneの再描画要求を落とさない。labelの変更は `TabSelection` やTarget/ACKを無効化しない。見出しは短UUID・active/terminal/stopped/appを維持し、明示名だけ別の表示として添える。消去後は端末タイトルを明示名として再利用しない。

| 操作と結果 | 照合する Witness | LabelCheck |
|---|---|---|
| rename成功 / 応答不明 | inspectのbefore。成功応答のafterもこれに一致させる | equals、正規化済みの要求名。成功応答のlabelも一致が必要 |
| rename・closeの取消 / 確実な拒否 | inspectのbefore | equals、contextで取得した旧明示名そのまま。trimしない |
| close成功 / 応答不明 | inspectのClosePlan.after。成功応答のClosePlanも予定に一致させる | absent、対象の消失 |

## 異常時とドメインの制約

- 正常は200と対応する厳密なresult。更新前の型/認証/対象/受付混雑の拒否は対応する400/401/409/429と厳密なcode。HTTP前段で確定したサイズ・Origin拒否は受付拒否扱い。504、切断、期限、応答形/HTTP status不一致、適用開始後に効果を否定できないエラーは結果不明（actorからは503）。特に停止要求後のBusy、部分回収、保存・公開の失敗は無変更を保証しない。 `SpawnFailed` はこの操作の有効な拒否codeにはしない。
- 対象に紐付くapp/viewの保護に触れる計画は既存の `plan_edit` で拒否し、成功や空状態として扱わない。新規起動・UUID再採番・旧形式移行は発行しない。通常サーバー再起動後の検証は保存される明示名とUUIDを対象にし、再起動前後のrunの一致は要求しない。
- 進捗台帳の固定定義・重みは F15 に従う。改名と終了の確認結果を記録し、 `T9.02.pane-management` の全体受け入れは残る構造編集と併せて判定する。

## 受け入れ基準との対応

- AC1: 両通常入口で既存方向キーが選んだUUIDとdraftのUTF-8入力により、actorのnullable Editを実行。改名・消去時の各完成VT、同じセッション内の兄弟runと、状態ファイル由来の各再起動後ラベルを比較する。
- AC2: ttyの単独確認とactorの変更計画を入力とし、対象PIDの回収、元の兄弟PID/UUID/run、照合済みのfresh入力を観測する。
- AC3: actorの停止slot、実TTYのzoomと親構成が入力。停止を起動せず、計画によるimpact表示、最終終了と外側TTY復元を確認する。
- AC4: inspect時のUUID/layout/focus、slotと保存Returnを入力に、競合fixtureから対象/生存/復帰run、global focus、親構成を変更し拒否または証明不能終了を確認する。
- AC5: bridge通信を切るfixtureを入力に、actor受理済み処理の一回の保存、応答分類、再送無し、inspect時に確保した後状態と照合した復帰を確認する。
- AC6: 実SSHと明示固定tab/paneを入力に、noticeと同read正常入力、管理requestゼロを観測。既存の分割・方向/タブ移動・zoom・tab/workspace管理回帰を流す。
- AC-I1: TTYのP/xとEscape/Ctrl+C、actorのcontext label/UUIDを入力に、各画面とdraft破棄を観測する。
- AC-I2: TTYのEnter、単独y、n/Escape/Ctrl+C、複合キー、括弧付きpasteとmouseを入力に、改名確定とclose確定の区別を確認する。
- AC-I3: 実TTYから方向キー→P→編集→x→y→fresh入力を流し、外部管理操作無しで存続runへの入力を観測する。
- AC-I4: 元描画Target/ACK、actor witness、保存Returnと最新connectionを入力に、取消や成功/不明後の検証、初回投影とACK、親消失後の同runまたはTTY復元を確認する。
- AC-I5: 同readの後続キー、分割された貼り付け/入力とmouse、復帰直前のTTY保留byteを入力に、PTY側で漏れが無く、復帰後のfresh入力だけが届くことを確認する。

## 検証と作業分解

1. **契約・actor**（独立taskcheck）。private bridgeの `pane_management.rs` で認証・remote経路なし・サイズ・必須nullable・digest不一致・準備後切断・停止後の結果不明を検証。domain/actor fixtureで一枚削除とzoom解除、親連鎖、app/view保護拒否、非可視run入替と親focusの不一致、既存保存のnullable round tripを検証する。
2. **TUI・復帰**（独立taskcheck）。既存tab/workspaceの非専用504をUnknownへ揃え、専用workspace/pane応答だけ128 KiB、通常statusは8 KiBの読取り境界を実HTTPクライアントで確認する。decoder/interactiveの管理read境界、同readの固定scope拒否、UTF-8 draft、status分類、visible metadata、以前のReturnの保持と拒否を検証。pre-ACK入力を保留した状態と、別のrunへ付け替えたfixtureを実際に通して否定する。
3. **実TTY・利用手順**（cross）。 `scripts/smoke_terminal_pane_management.py` を既存workspace smokeのfixture/LocalTap/VT観測で作る。 `rename_and_clear_restart`、`close_only_selected_and_send_fresh`、`stopped_zoom_and_parent_return`、`last_pane_restores_tty`、`stale_layout_focus_or_run`、`lost_update_reply`、`remote_and_fixed_scope_notice` のケースで画面、実PTYの入出力/PID、保存状態を観測する。複数paneではprefix+Tabで保存focusと違う入力対象も選び、そのpaneだけを変更することを確かめる。競合の負対照は同UUIDの別runと親focus変更を実際に発生させ、保留・同readキーは実TTYへ送る。回帰修正時は該当する一件を隔離して負対照条項どおりに検証する。

関連するRust releaseテスト、 `cargo fmt -- --check`、既存tab/workspace管理と分割・フォーカス・zoomの関連smokeを共有release targetで実施する。結合smokeはコミット済みの固定候補を作業フォルダ外のworktreeで起動して行い、隔離state/portだけを使う。最後にcrossとfresh独立レビューを行う。既存の層と接続手順内で3タスクに分解できる。
