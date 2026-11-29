# 仕様　通常TUIで既存のペインを別のタブへ移す

## 概要

Linuxの通常TUIで `Ctrl+B M` を押し、画面で選択中の端末を既存タブまたは新しいタブへ移す。移動と空の親の整理を一件として保存する。端末の実行を保ち、移動先の描画とACKを確認した後に同じrunへ入力を戻す。

## 設計方針

- 同タブ配置と同様に、ローカルの管理経路を `Begin → Prepare → Apply → Verify` とする。Beginで表示する候補の開始時点を固定し、PrepareとApplyで同じ予定を作る。編集のための永続台帳を持たず、既存Hubの直列処理、現状態の比較、現在形式の保存を使う。[判断の記録](decisions.md)
- 新しい編集は端末の葉と登録上の所属を動かす。実行の所有者は維持し、所属の変更で必要になる失効と通知を保存・公開の境界で処理する。通常TUIには一覧と確認を追加し、配置変更と同じ入力保留・再開の境界を共有する。

## 対象範囲

- `crates/domain/src/operations.rs` のprivate Edit／木と既存validate、`crates/protocol/src/local_tui.rs` の管理型、`crates/server/src/runtime/http.rs` のLinux用ルータと専用ハンドラ、`runtime/panes` の観測・計画・適用・所属変更、`runtime/git_history/graph_identity.rs` の固定照会を対象とする。
- TUIの `input.rs`・`interactive.rs`・`connection`・`view/tab` で管理キー、候補・確認、移動先接続を扱う。既存の画面照合と入力gateを共用する。実TTYの根拠は `scripts/smoke_terminal_pane_arrangement.py` と `scripts/smoke_terminal_pane_management.py` のfixture、利用手順の入口は `docs/tui.md`。

## 依拠する既存の事実

- 移植元では移動先の保存フォーカスの右に挿入し、元の空の親を整理した後に移動先を選ぶ。固定TypeScript版の `packages/server/src/session/SessionModel.ts::{moveToTab,moveToNewTab,closeEmptyTabShell}` が出所（版と固定パスは [research冒頭](research.md)）。Rustの `operations.rs::{remove_leaf,split_leaf,set_focus,remove_tab}` と `validate.rs::snapshot` は木と親の整合を作る。`topology.rs::{plan_edit,protected,apply_change_inner}` は既存バインドと実行の追加・削除を扱う。`hub.rs::publish_domain` は保存効果を確認してから `source.rs::Source::publish` へ進む。（F1〜F9）
- `graph_identity.rs::{Probe,query}` は固定Git照会と有界の結果を扱う。`hub.rs::worktree_targets` はproject優先で、最初のタブの先頭の葉と現在cwdの取得経路を持つ。既存のグラフ向け `Probe::identify` は `HEAD^{commit}` を必要とする。（F4・F5・F13）
- `hub.rs::{fresh_slot,completion_settled,revoke_prompt,forget_graph_run}`、`notifications.rs::{NoticeState,WaitingNotice,CompletionScope,ObservedLiveNotices}` は実行、保持中の通知とwatch、完了の物理証拠を別々に持つ。`source.rs::scope_snapshot`、`agents/binding.rs::pane`、`panes/operator_jobs.rs::operator_location_slot`、`panes/graph_delivery/authority.rs::GraphWrite::with_current` が現在の所属を扱う。（F9〜F12・F17）
- `input.rs` のprefix、`view/tab/machine.rs::{choose,list_frame}`、`connection/tab.rs::{arrangement_screen,verify_arrangement_screen}`、`view/tab/pane_arrangement.rs::{reconcile_arrangement,arrangement_projection_ready,finish_arrangement}`、`view/tab.rs::{write_overlay,display_tab_with_stopped}` が一覧、描画、復帰の出発点。試験の物理読み取りと実ACKは `scripts/smoke_terminal_pane_management.py::OrdinalTap` を起点とする。（F14〜F16）[調査結果](research.md)

## インターフェース / データ構造

`POST /api/v1/terminal/move-pane` はLinuxの `local_terminal_router` のみに置く。通常のlive session／Host・Origin検査、`soda-connection-id`、JSONを使用する。入出力の各上限は128KiB。公開構造Editのデシリアライズには追加しない。

```text
Destination = Existing { workspace_id, tab_id } | NewTab { workspace_id }
Source = { screen: ArrangementScreen, edit_connection_id, digest }
Choice = { destination: Destination, tab_label: string|null, anchor_id: Uuid|null,
           disabled: Reason|null, digest }
TargetWorkspace = { workspace_id, label, choices: Choice[] }
Expected = Before { source: Source }
         | After { screen: ArrangementScreen, edit_connection_id, previous_workspace_id,
                   previous_tab_id, digest }
Plan = { source: Source, destination: Destination, choice_digest, scope_digest,
         reserved_id, closes_tab, closes_workspace, after: Expected::After, digest }

Begin { screen }                       → Begun { source: Source, source_label, targets: TargetWorkspace[] }
Prepare { source, destination, choice_digest } → Prepared { plan: Plan }
Apply { plan }                         → Applied { after: Expected::After }
Verify { expected: Expected }          → Verified
```

- 操作・結果・移動先・`Expected` は必須の種別タグ。IDとdigestは管理型と同じ型に揃え、nil、重複、不正なscope・種別・操作型、未知フィールドを拒否する。nullable欄は必須。`NewTab` の `tab_label` と `anchor_id` はnull。`ArrangementScreen` の可視runはpane UUID昇順で、入力先は選択paneの可視runまたはnull。Shapeの上限を入出力両側で検査する。
- 対象はsnapshot順の非空workspaceとタブ。現在タブは既存タブ候補から外す。ワークスペースは64件、既存タブ全体は64件、新規タブ候補はワークスペースにつき一件。各タブに最低一葉があり、全paneは64に収まる。候補に含める名前は制御文字を空白に置き換えUTF-8境界で128 bytesまで。保存値は全値を使う。最悪エスケープ・各UUID・各digestを含む128KiB以下の形を契約試験で確認する。
- `digest` は型ごとに独立したdomain prefix付きSHA-256を既存と同じJSONシリアライズへ適用する。`Source` は元grant、元workspaceのメタデータ（label、cwd、project、group、active tabとタブID順）、元の完全なTab、全端末slot `(pane_id, run_id|null, active)`、保存全体focus、画面を束縛する。`Choice.digest` は元Source、移動先workspaceの同じメタデータ・移動先種別と、既存タブなら完全なTabとその全端末slotを束縛する。別workspaceの識別に使う先頭leafの構成とslotは元・先双方で束縛する。Beginの全候補は同じdocumentと重複除去した全slot採取から作る。Prepare/Applyは選んだ候補だけを再計算する。
- `After.digest` は元grant、両workspaceと元・先タブの移動後の状態、対象全slot、全体focus、画面を束縛する。消えた元workspace／タブは同じIDの不在で表す。タブを作る場合は同じworkspaceに属することを確認する。`saved_ms` は各照合対象から外す。`Plan.digest` は元Source、候補、二者のworktree照合結果、予約UUID、後始末の表示値、Afterを束縛する。digestは比較に使い、権限はlive grantとアクターの再検証で決める。

## 振る舞いの詳細

```mermaid
sequenceDiagram
    participant T as 通常TUI
    participant H as ペインHub
    participant S as 保存と公開
    T->>H: Begin（元WS）
    H-->>T: 元と各候補の観測
    T->>H: Prepare（元WS、選んだ候補）
    H-->>T: 予定結果と確認内容
    T->>H: Applyを一回送信（元WS）
    H->>S: 移動と空の親の整理を一回保存
    S-->>H: 保存効果と所属の公開
    H-->>T: 適用結果（喪失時も再送なし）
    T->>H: Verify（候補WS、予定結果）
    Note over T: 候補を描画し実ACKを確認
    T->>H: 最終Verify（同じ候補WS）
    Note over T: 最終描画と入力先の確認後に入力再開
```

### 計画・保存・worktree

1. Beginは元WSと `ArrangementScreen` を照合する。元は現在の局所選択で、可視の端末葉を要求する。停止を含む現行slotを採る。移動元の表示専用葉は拒否する。構造や既存保護から選べないと判明した候補は理由付きで無効にする。worktree可否は選択後のPrepareで最新値を調べる。
2. Prepareは元grant、選択時の `Choice.digest`、元と先の全関連slot、保存フォーカスを再確認する。同じworkspaceはそのまま進む。別workspaceは各識別cwdを `project_dir`、最初のタブの最初の葉が端末ならその端末cwd、保存workspace.cwdの順で得る。既存の `worktree_targets` とforeground／OSC 7／保存された端末cwdの優先規則を使う。調査に使った位置の元workspace・pane・run・取得元・文字列を保持し、有界照会の後に同じか再確認する。各段で二者を合わせて既存 `OperationPool` の2秒以内に照合し、調査中にHubが別の構造編集を実行しない。
3. 移動用の `Probe::identify_worktree` を既存 `query` と `ParentDir` に組み、既存のグラフ向けHEAD条件は維持する。固定 `rev-parse --is-inside-work-tree --path-format=absolute --git-common-dir --git-dir` の結果が正常なworktreeなら共通ディレクトリとworktreeメタデータディレクトリの絶対パスの組を使う。明確な非repositoryの終了と診断だけが非Git。bare、壊れた・不明な応答、Gitなし、権限、期限、位置差し替えは判定不能で拒否する。両worktreeの組が同じか、両非Gitでworkspace.cwdの末尾区切り以外が一致するときに許可する。Applyではキャッシュを使わず同じ手順を繰り返し、Prepare時の識別値・比較根拠と一致させる。
4. `Edit::MoveTerminalPane` を内部構築専用とする。予約IDはPrepareが発行し、既存タブならsplit ID、新規タブならtab IDとして使う。元文書全エンティティとの非衝突とnilを検査する。元の葉を外し、空枝を畳む。元に残るペインの順・比率を保ち、保存focusを失った元タブは最初の葉へ、active tabを失った元workspaceは先頭の残存タブへ救済する。両タブの拡大は解除する。既存の移動先では保存フォーカスの右に比率0.5で挿入し、新規では末尾に空ラベル・移す端末一つのタブを追加する。その後、空の元タブと空の元workspaceを整理し、移動先UUIDで検索し直して全体focusを設定する。ペインのメタデータ、グループ、無関係の分割を保持する。
5. 元に移動ペインを指すビュー（タブ対象のアンカーを含む）や後始末で失われる保護対象があれば、既存の `protected` 比較で拒否する。先の保存フォーカスがアプリ葉でも、挿入後にアプリとビューのbindingを維持できれば、その葉の右に配置する。`Change.added` と `removed` は常に空で、`SessionDocument` の既存予算と検証を通す。稼働中のoperator起動予約と停止遷移がある移動元に対してはBusyを返す。安定して停止したペインは移せる。
6. Applyは元grantと予定を照合し、予約IDを使って同じEditおよびAfterを再計算して比較する。最後にlive grantを確認してからHubが一件の保存を所有する。通常の構造適用を使い、受付後のHTTP切断では処理を巻き戻さない。保存・公開後に実際の全slotを再観測し、予定Afterとの一致で成功とする。移動元と先の実行の同一性はSlotの連続性とrunで確認し、PIDは実結合fixtureで観測する。

### 所属変更での失効と引き継ぎ

- 対象は移したペイン一つ。同期の切替を保存効果 `Replaced` の確認後・`Source::publish` の直前にHubで行う。通常の保存・fault判定は共有し、同じアクターターンで完了する。確実な未保存時には元の通知・権限を保つ。切替中はHubが別の認可操作を処理しない。保存置換済みなら後片付けがエラーでも所属切替を行う。保存だけ進み公開できない場合は既存のfault扱いに従い、古い権限で処理を続けない。
- 同一run・handle・capability、親agent報告・session・子agent情報、report originとrunに属するturn追跡を保持する。`revoke_report`／`clear_report` は使わない。移動で失効する弱い `active_prompt` は `revoke_prompt` で閉じ、通知の返信・要約は旧notice gateとreply attemptを閉じる。これらのgateは既存の実書込みと順序付け、公開後の残りbyteを拒否する。既に書いたbyte・保存した結果は巻き戻さず、既存の部分成功の扱いに従う。新しい要求のworkspace／tab／pane／runは現在の所属で照合する。拡張へ新scopeを同期公開し、旧workspaceの `BindingScope` とGraphWriteは現行membershipで拒否する。
- workspaceが変わる場合にSlotの `NoticeState` の `WorkspaceChanges` を移動先へ付け替える。タブだけが変わる場合も旧タブ起点の返信を失効させ、watchは同じものを使う。旧noticeのlive gateを閉じる操作の中で未消費ペイロードを採る。消費済みの場合も保持中のreply gateを閉じ、旧empty／remote-emptyも閉じる。元noticeが既に消費／失効していれば新noticeを作らない。待機中は新UUID・新gateで同じ種別と発生時刻を出す。完了済みはSlotの同一の稼働runと `CompletionScope::publish` の手入力・foreground・retiredを確認し、通る場合だけ同じ物理証拠・発生時刻を新UUID・新gateへ付け替える。通知UUID候補は保存前に一件分を用意する。古いreply attemptやsummary actorは移さない。完了証拠のwatchは既存証拠のgate下で更新し、退役通知を取りこぼさない。元と先のwatchを進め、公開後の取得は新しいTargetと新しいwatchで投影する。同一workspaceのwatchは一つとして扱う。
- 開始前の `CompletionScope` はrunを維持し、次の既存admissionが現在の所属でbindする。`started` で未確定のflightは旧admissionを引き継がず、scopeをcancelして `completion_check` から外す。遅い応答はポインタ一致検査で失効させ、同じflightの再送を行わない。既に確定した証拠は上の再投影条件を通す。次の正当な完了は既存の報告経路で処理する。
- workspace変更では移動ペインのgraphサンプリングと観測を外し、触れるlinkの保留候補・承認を失効させ、現在の所有者で再評価する。設定・履歴・配送済みturnの重複抑止は保持する。旧所属で取得した遅い観測は捨て、新所属の観測を上書きしない。既存接続からの新しい操作は通常のscope・run照合に従う。通知・グラフ・operatorの失効は現在の実行そのものの失効と扱わない。

### 一覧と入力再開

- `Ctrl+B M` を押すと移動元ID・名前・停止印と種別選択を表示する。上下／`j/k` とEnterで表示する一覧を選ぶ。既存タブはworkspace→tabのsnapshot順、新タブはworkspaceのsnapshot順。選択行を追ってスクロールし、上下末尾で止める。UUIDの先頭8文字を優先し、候補間で重なる場合は区別できる長さまで伸ばす。名前は残り幅で省略する。対象なし・無効行は理由を表示して選択を保つ。EnterはPrepareと確認画面まで進む。確認画面は元、先、種別、消える元タブ・workspaceの有無を示し、実描画後の独立した単一 `y` のreadだけがApplyを送る。Esc・Ctrl+C・確認中の `n` は取消。必要行と識別子を描けない画面（一覧5行×24列未満、確認6行×32列未満を含む）はサイズ案内と取消だけを受け付ける。リサイズ後は同じUUIDの選択を再描画する。
- 元は局所active、明示停止選択、拡大pane、初期選択のうち画面で選択・描画できる現行端末とする。元が停止中なら `input:null` を使う。移動先に他のliveがいても `display_tab_with_stopped(... require_pane_choice ...)` で移した停止ペインを表示し、別の稼働先を明示的に選ぶまでナビゲーションに限る。既存の同一タブ専用Returnを移動元の代用にせず、残る親を含めたbefore／afterを使う。別scopeへ切替時は旧Returnを持ち越さない。
- Begin以降のpendingを、同タブ配置の `pane_arrangement_pending` の既存所有と共通predicateに寄せる。Editorと管理リクエスト型は各操作で持つ。通常入力・マウス・通常描画・ACK後の再開条件・終了の分岐に新たな並列gateを作らず、`suspend_for_switch`、`write_overlay`、`display_tab_with_stopped`、projection readiness、`FrameWitness` の再計算を同じ段階で使う。閲覧スコープの比較は `ArrangementScreen` を共用し、両側の履歴は移動のVerifyが持つ。
- Apply成功および不明はPrepare時のAfter、取消および確実な未適用は開始時のBeforeだけを期待値にする。Verifyは元または候補WSのlive grantを受け付ける。それぞれを認証し、digestの入力には発行した元grant IDを使う。Begin／Prepare／Applyは元grantに束縛する。候補を開き、構成、画面、nullableな局所入力先を比較し、その候補WSでVerifyしてから表示する。候補から取得した値で期待値を更新しない。
- gateを維持して実描画し、接続世代、保留イベント、画面と全可視runの最新投影・成功ACKを満たしたら同じ候補WSで最終Verifyする。可視runが空でも実画面の描画を要求する。応答後に世代と投影を再照合し、新しい `FrameWitness` を伴う最終描画後にpendingを解除する。復帰中にscope、構成、runが変われば、入力を遮断したまま理由を表示し、外側TTYを復元する。
- 開くreadの後続、各画面切替の同じreadの尾部、描画前の保留byteを隔離する。確認の単一 `y` は元物理readで判定する。貼り付け開始・継続・終端はpending中もdecoderで追跡し、確定やPTYには使わない。候補の描画・ACK・最終照合中の入力も捨て、正規の終了キーを保つ。固定ペイン、固定タブ、実SSHでは `Interactive`／`Viewer` の既存の制限と同じ場所で入口を拒否し、overlay・管理HTTPを開始せず同じreadの通常byteを既存経路で処理する。

## ドメイン固有の考慮

移動の同一性は元と先の全端末UUID・run・停止状態で判定する。実試験では実PIDとPTY出力も比較する。再起動後は現在形式の保存から構成とフォーカスを確認する。既存のRustサーバーを使い、初回移行・旧互換・遠隔編集を範囲から外す。完了時に固定基準 `T9.02.pane-management` を既存受入と合わせて判定する。[要件](requirements.md)・[プロジェクト規約](../../../AGENTS.md)

## エラー処理 / 異常系

- 型付き拒否は401 `unauthorized`、400 `invalid_input`、429 `busy`、409 `target_changed`・`protected`・`different_worktree`・`worktree_unavailable`・`limit`。本文上限超過は413。契約上確実な受付前拒否と、アクターが未適用を確認して返す拒否だけをBefore復帰候補とする。候補のPrepare拒否は元の観測と行を保持して理由を表示し、選び直すか取消を選べる。読取段階の取消ではApplyを送らず、Beginの応答期限内にBeforeを得られれば照合して戻る。元証明を得られない場合や失効している場合は入力を保留して安全終了する。
- transport切断・期限超過・不正または不一致の応答・保存や公開の確実な判定が得られないApplyは結果不明。更新を再送しない。Afterを照合できる場合だけ移動先へ進み、Beforeが一度見えただけでは未適用と判定しない。復帰不能時は対象と理由を表示し外側TTYを復元する。通信は既存 `OPEN_DEADLINE`（10秒）、候補描画・ACKの復帰は `RESTORE_TAB_TIME`（20秒）と既存の終了制御を使う。

## 受け入れ基準との対応

- AC1: 通常TUI一覧から選んだ既存タブのUUID、fixtureの元・先の葉と境界、Prepareの予約splitが入力。同一・別workspaceで保存と完成VTを比較し右側挿入と既存比率、IDの一意性を観測する。
- AC2: 同一・別workspaceのfixture、一覧で選んだworkspace UUID、予約tab IDが入力。保存先に予定IDのタブと元ペインが一つだけあることを観測する。
- AC3: 元に複数ペイン、別タブあり、唯一タブと唯一ペインのfixtureが入力。開ける元、削除された空の親、同一workspaceに新タブを作る場合、最終focusを保存と画面で照合する。
- AC4: Begin時の全slot、拡大と非表示runを含む元・先のstatus PID、停止した元・移動先の別liveが入力。各実PTYの継続とfresh receipt、停止選択での無入力を観測し、隔離stateで通常再起動後の構成・focusを照合する。
- AC5: 同一worktree内の別cwd、linked worktree、HEAD未作成repo、非Git同一・別cwd、混在、表示専用アンカーとアプリ／ビューbindingを持つfixtureが入力。許可・拒否理由と無変更、既存bindingを照合する。
- AC6: 別の局所選択と保存focus、fixtureで差し替えた可視・非可視run／構成、失効grant、現在と旧所属の通知watch・保持中候補・graph／operator要求を入力とする。拒否後の状態、新旧所属の権限と遅い応答の遮断、復帰中の変更時の安全終了を観測する。
- AC7: actorの保存停止点とHTTP tapによる未着手・受付後切断・適用後応答喪失が入力。保存一回とApply一回、Beforeしか見えない状態での入力停止、予定Afterでの新しい入力を観測する。
- AC8: 引数なし・絶対state dir、固定タブ・固定ペイン・実SSHで物理開始キーと通常byteを入力する。通常の二入口で移動を完了し、拒否時は管理要求ゼロと同じreadのreceiptを照合する。
- AC9: 先行同タブ配置・分割・選択・拡大・タブ／workspace選択と管理の操作fixtureが入力。共有gateの変更後に既存の利用経路と同じ結果を観測する。
- AC-I1: 実TTYの `Ctrl+B M`、Esc・Ctrl+Cと、同じ名称のworkspace／tabのfixtureが入力。短いUUIDと操作・元の表示、取消時の保存無変更を観測する。
- AC-I2: 空の親が生じる予定の確認画面、独立 `y`、取消、同じreadの尾・マウス・貼り付けが入力。確認で消える親の表示、意図した一回だけのApplyと取消時の元実行を観測する。
- AC-I3: pane上限までの候補、狭くして拡大し直した外側TTY、上下キーと確定／取消が入力。末尾のUUIDまで選べること、縮小中の確定抑止、マウスなしで通常入力へ戻ることを観測する。
- AC-I4: 元／候補WSの証明、安定した可視実行の最新投影、実画面と実ACK、最終Verify応答が入力。成功・取消・確実な拒否・停止で、入力の開始時点と行き先を比較する。
- AC-I5: `one_outer_read` と実TTY・HTTP/WS tapで、開くreadの続き、段階切替のread、分割paste・マウス、pre/post-ACKと最終描画前の入力を注入する。復帰後のfresh入力だけが照合済みrunへ届くことを確認する。
