# 構造設計　通常TUIで同じタブのペイン配置を調整する

## アーキテクチャ概要

既存のペインアクターが構成と端末実行を観測し、木の変更と保存・回収を直列に適用する。TUIが保持するのは編集中の証明、下書き、確定計画と復帰状態。サーバー側の共有範囲は指定端末のslot観測までとし、配置操作の証明と既存の改名・終了の証明はそれぞれのmoduleに置く。利用者の操作・wire契約・受け入れ条件は [design](design.md) に従う。

```mermaid
flowchart LR
    UI["Viewer / 配置エディター"] --> C["TUIのprivate HTTPクライアント"]
    C --> H["Linuxのlocal terminal router"]
    H --> A["配置操作 / ペインアクター"]
    A --> S["指定端末のslot観測"]
    M["既存のペイン改名・終了"] --> S
    A --> P["既存の plan_edit / apply_change_report"]
    P --> D["domainの木編集と検証"]
    P --> O["PTYの回収・保存・公開"]
    UI --> V["候補のTabConnection / 描画・ACK"]
```

## コンポーネント / モジュール

| モジュール | 責務と依存 |
| --- | --- |
| `crates/domain/src/operations.rs` | `Edit::SwapPanes`、`MovePaneToEdge`、`ReplacePane` を内部構築用に追加。葉交換、既存 `remove_leaf/split_leaf/set_focus`、同一タブ内の `ClosePane` が使う削除・ビュー処理を組み合わせる。 `nearest_parent_split` を、Beginの境界提示と変更時の同一親検査で共用する。比率の適用は既存 `Edit::ResizeSplit`。既存validateで計画済み文書を検証し、開始文書でも予約split IDの衝突を調べる。 |
| `crates/protocol/src/local_tui.rs` と `runtime/http{.rs,/pane_arrangement.rs}` | 配置用のRequest/Reply、既存 `DisplayedRun` と `TabManagementFocus` の利用、専用128 KiB制限、Linuxのlocal router登録。HTTP側は認証・grant・本文・statusの対応を持ち、構造編集は `Hub::call` へ渡す。 |
| `runtime/panes/{mod,hub,pane_arrangement}.rs` | `Operation::ArrangeTerminalPane` を認証済みアクターへ送る。 `State::arrange_terminal_pane` がBegin/Prepare/Apply/Verifyを処理し、配置専用の `observe_witness` と `plan_arrangement` で観測・同一計画の検証を行う。保存・回収には `topology.rs::plan_edit/apply_change_report` を使う。 |
| `runtime/panes/{topology,pane_management}.rs` | Linux限定の `State::observe_terminal_slots` を薄く共用する。既存 `pane_management::pane_slots` と新しい配置側が各自のscopeから端末IDを選んで呼ぶ。既存の `PaneWitness/TabProof`、ラベルの正規化、戻り先の判定は現在のmoduleが持つ。 |
| `tui/src/{input,interactive,view}.rs` と `view/tab.rs` | 入力decoder、物理readの確定条件、通常と固定／遠隔の分岐を扱う。 `Viewer` は配置中の入力gateと停止選択を所有し、描画、ACK、接続状態、通常入力への復帰を一箇所で管理する。 |
| `tui/src/connection/{tab,pane_arrangement}.rs` | `Endpoint::arrange_pane` がprivate通信と応答分類を担当。 `TabConnection::arrangement_screen` で元画面を採取し、 `verify_arrangement_screen` が候補のscope・layout・保存focus・可視run・選択pane・入力先を比較する。候補に渡す `initial_focus` は比較済みの `selected_pane_id` から設定する。 |
| `tui/src/view/tab/pane_arrangement.rs` | `begin_arrangement` が局所選択とエディターを開始し、 `reconcile_arrangement` が期待証明と候補を比較する。 `finish_arrangement` は候補の描画・ACK完了後から最終照合、再描画とgate解除までを持つ。 |

配置用の3つの内部 `Edit` variantには `#[serde(skip_deserializing)]` を付ける。公開HTTPの汎用 `Edit` デコードからこれらを作れないことを試験する。新設するprivate handlerだけが、配置用wire型から内部Editを組み立てるアクター操作へ伝える。 [design「アクターの変更計画と適用」](design.md)

## インターフェース / データモデル

- **共有するslot観測**　`async fn observe_terminal_slots(&mut self, ids: impl IntoIterator<Item = Uuid>) -> Result<BTreeMap<Uuid, (Option<Uuid>, bool)>>` の境界では指定IDをUUID昇順で処理し、slot存在確認・refresh・runと稼働状態の取得だけを行う。refreshで `ShutdownIncomplete` を検出した際のfault処理もここで共用する。呼出側がエラーを各操作の拒否／不明へ分類し、観測範囲、画面順、ハッシュ対象を決める。既存呼出側はworkspace範囲、新規呼出側は同一タブ内の全端末。元の端末が拡大中でも全端末のrunを採取する。
- **配置専用の証明**　`Screen.selected_pane_id` と `Screen.input: Option<DisplayedRun>`、 `saved_focus` を独立に持つ。可視run集合が非空で選択paneが停止という組を許し、 `input=None` に束縛する。 `Witness` は元WSの `edit_connection_id` も保持し、画面の証明に全元runと完全なタブ値・元接続IDのハッシュを加える。Prepare/Applyは元接続IDと現在grantを一致させ、Verifyは候補のlive grantで認証しつつ期待する元IDで再観測する。既存 `TabProof` の型・検証条件は維持し、配置側は既存のsourceラベル除外を引き継がない。
- **計画**　`plan_arrangement` は、現在の文書とslot観測、照合済みbefore、intent、予約split IDを入力とし、domain `Change` と予定afterを計算する。Prepareが一度発行するsplit IDをApplyでも使用する。Applyは現在のbeforeを比較してから再計画し、外部入力のintent、予約ID、元grant ID、after、plan digestを厳密に照合する。変更なしを表すPrepareの結果からはApplyを作れない。 `Verify` は候補の接続grantで現在のWitnessを照合する読み取り操作。
- **wire境界**　Request/Replyは未知欄を拒否し、 `input`、 `saved_focus`、 `label`、 `boundary`、 `split_id` 等のnullable欄には既存の `required_option` 相当を適用する。TUIは応答種別だけでなく、Beginの元画面、Prepareのbeforeとintent、予約IDを許す種別、afterの同一scope、Applyのafter完全一致を検証する。全長ラベルはアクター内の観測値に含め、候補行は256 bytesの表示用サマリーを返す。HTTPクライアントは既存 `OPEN_DEADLINE`（送信・応答本文それぞれ10秒）と `bounded_body_with_limit` を使う。
- **TUI状態**　`Viewer.pane_arrangement_pending` が編集中と復帰中の両方を覆う。編集中はエディターが固定beforeと下書きを持つ。復帰中のpendingは期待Witness、候補WSの世代、実描画の完了と復帰期限を持つ。 `Viewer.arrangement_stopped_selection` は停止選択のpane UUIDを描画に渡す。 `active` は現行どおり稼働上の入力先に使い、停止選択では `None` と `require_pane_choice` を保つ。明示的な稼働pane選択とscope変更で停止選択を消す。

## 処理フロー / シーケンス

```mermaid
sequenceDiagram
    participant T as TUI
    participant A as ペインアクター
    participant W as 候補WS
    T->>T: 入力を閉じて元画面を固定
    T->>A: Begin（元WS grant）
    A-->>T: before と選択肢
    T->>A: Prepare（before と intent）
    A-->>T: 同じbeforeに対する計画
    opt 物理キーで明示確定
        T->>A: Applyを一回（元WS grant）
        A->>A: 再検証・適用・実after照合
        A-->>T: 成功・拒否・不明
    end
    T->>W: 候補を接続して画面・runを照合
    T->>A: Verify（候補WS grant）
    T->>W: 候補画面の描画と現在投影へのACK
    T->>A: 最終Verify（同じ候補WS grant）
    A-->>T: 照合結果
    T->>T: 世代等を照合し再描画、新FrameWitness
    T->>T: gateを解除してresume_input
```

1. Begin前に既存の `suspend_for_switch` を通し、元WSを保持する。 `input/interactive` と `Viewer::is_boundary` は、通常入口だけを操作境界にし、同readの残り・未完の貼り付け・各画面へ移る前の保留byteを隔離する。制限scopeの説明は境界を作らず通常入力を通す。置換の `y` は最終画面描画後の元readが単独 `y` のときだけ通す。
2. アクターはBeginで照合したscopeと全元slotを基準に、PrepareとApplyの両方で再観測する。適用直前のgrant再確認から `apply_change_report` までを一つの認証済みjobに置く。受付後はアクターが所有し、HTTP待ちの取消が保存・回収を中断しない。
3. 取消・確実な拒否・no_changeはbefore、成功・Apply不明は準備済みafterで復帰する。候補WSを持ったままVerifyし、 `display_tab` を保存focus書込みなしで呼ぶ。 `RESTORE_TAB_TIME`（20秒）は候補の描画とACK待ちに適用する。元証明を取得できないBegin失敗と、候補を照合できない経路は外側TTYの復元へ進む。Apply不明は再送しない。
4. `resume_input`、通常loopからの送信、マウス転送と `can_reconnect` は配置pending中の通常復帰を遮断する。候補の実描画、settled、保留無し、各可視runの現在シーケンスに対するACKを通常loopで確認し、pendingを保持したまま `finish_arrangement` に入る。空の可視runでも実描画を確認する。
5. 最終Verifyは同じ候補のgrantで行い、応答後に世代・期待Screen・停止選択または稼働上の入力先・投影・保留状態を再確認する。最後の `redraw` はgateを閉じたまま完了させ、稼働先の `FrameWitness` が今回の描画と現在のACKに対応することを確認する。描画中にキューへ入った構成・run変更も見逃さない。停止選択の末尾は画面を確認し、PTY向けの描画証明を要求しない。照合がそろったら保留入力の隔離を保ってgateを解除し、 `resume_input` を明示的に呼ぶ。失敗時はgateを保持して終了する。

## 設計判断

- slot観測を共有する範囲に収めると、refresh・fault処理を一箇所で維持しつつ、既存の改名・終了に固有のscope・ラベル・復帰契約を保てる。配置型を従来の `TabProof` に混ぜる方式では、停止選択と可視liveの混在を許す条件が既存操作へ広がる。
- 既存アクターの直列化とbefore/afterの比較で同時確定を扱い、編集状態の保管・期限切れ掃除・再接続時の台帳管理を増やさない。Prepareの予約IDをApplyで検証して再利用することで、木の再計画と不明応答後の照合が同じ識別子を参照する。
- 入力gateの解除を最終描画より後に置き、ACKに伴う通常経路へ入力を明示的に戻す。局所の停止選択を `active` へ入れる方式では、画面の選択と実runを要求する既存の入力経路が同じ値を共有してしまう。

## tasks への申し送り

1. **domain／protocol／server**。ドメイン木編集・非公開variant、wire境界と128 KiB、薄いslot共有、アクターの計画・適用順序をまとめる。依存順は木と型、サーバー契約、アクター競合。既存改名／終了の回帰、予約split IDの衝突、全元runの差し替え、受付後切断を検証し、独立タスク点検を掛ける。
2. **TUI**。1のwire契約を利用し、decoder・画面、候補Screen、停止選択、描画／ACK後のgateをつなぐ。独立タスク点検を掛ける。境界とデータ源の試験には、同じread、候補runの交代、最終Verifyの間の保留入力を含める。
3. **実TTY／利用手順**。1と2の固定binaryで両通常入口、遠隔・固定scope、64候補、応答喪失、停止／拡大を確認する。置換PIDは確認画面のUUIDに対応するfixtureのstatusから取得する。完成VT・ACK・実receipt・保存をつなぎ、利用手順と隔離スモークを整えて全体点検へ渡す。 [design「受け入れ基準との対応」](design.md)
