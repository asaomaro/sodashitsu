# 構造設計　通常TUIで既存のペインを別のタブへ移す

## アーキテクチャ概要

ペインHubが計画、保存と所属切替を所有する。ドメインは木とフォーカスの変更を計算し、TUIは一覧から移動先を選び、候補WSの描画とACKから入力を再開する。通信仕様、操作手順、受け入れ条件は設計書に従う。[設計書](design.md)

```mermaid
flowchart LR
    E[移動エディター] --> H[ローカル管理HTTP]
    H --> A[ペインHub]
    A --> W[木編集と両側の照合]
    A --> S[保存結果]
    S -->|置換済み| R[所属に依存する状態の切替]
    R --> P[Sourceの公開]
    E --> G[共有の入力再開 gate]
    G --> H
    G --> V[候補WSの描画とACK]
```

## コンポーネント / モジュール

| 箇所 | 責務 |
|---|---|
| `crates/domain/src/operations.rs` | `Edit::MoveTerminalPane` は内部構築専用とし、`#[serde(skip_deserializing)]` を付ける。元の葉と先の葉、空の親、保存フォーカスを一つの `Change` にし、`added`・`removed` は空。木は既存の編集関数とvalidateで扱う。 |
| `crates/protocol/src/local_tui.rs`、`runtime/http.rs`、`runtime/http/pane_transfer.rs` | 128KiBのprivate Request/Reply、セッション・live grant、body/statusの検査を持つ。HTTPから `Operation::MoveTerminalPane` を既存jobに渡す。公開Editとリモート転送がこの操作を構築できないことを契約試験に含める。 |
| `runtime/panes/pane_transfer.rs` | 元と先の観測、Beginの候補、Prepare／Applyの再計画、Verifyの比較を担当。slot採取は `pane_management.rs::observe_terminal_slots` を使う。worktreeの場所は `hub.rs::worktree_targets` と `graph_worktrees.rs` の既存規則、固定照会は `git_history/graph_identity.rs::Probe` と有界 `OperationPool` を使う。グラフのHEAD条件とキャッシュはこの計画から独立させる。 |
| `runtime/panes/{topology,hub,source}.rs` | `plan_edit` の保護比較、移動用Changeの適用、保存後の切替、公開を既存のHubターンに収める。`Source` は公開後の文書・リビジョン・トポロジーを所有する。 |
| `runtime/panes/{notifications,graph_sampling,graph_delivery}.rs` | 通知の旧gateと物理証拠の所有を分ける。対象ペインの所属依存通知だけを切り替える。別workspaceへの移動では旧観測から作った候補・承認を失効させ、配送済みの履歴を保つ。 |
| `crates/tui/src/{input,interactive}.rs`、`connection/{tab,pane_transfer}.rs`、`view/tab.rs`、`view/tab/{pane_arrangement,pane_transfer,layout_restore}.rs` | decoderと制限経路、型付きHTTP、画面比較、操作別Editor、Viewerの共有復帰状態を分ける。`layout_restore.rs` には既存の候補復帰処理を移し、二操作のVerifierだけを振り分ける。 |

Rustの起点と調査時の版は研究結果に記録している。[調査結果 F7〜F17](research.md)

## インターフェース / データモデル

- **移動の計画と観測**　プロトコルの `Source` と `Choice` をBeginの入力状態、`Plan` を適用に使う。サーバー内部では、選んだ元・先のscope、二者の現在worktree識別、全端末slotから `Change` と `After` を構築する。表示上の `ArrangementScreen` はTUIが比較できるscope・木・可視run・選択・nullable入力先を持つ。移動専用の `Expected` はサーバーが比較する全端末slot・所属と元の空の親の状態をdigestに束縛する。
- **保存と公開**　現行 `hub.rs::publish_domain` を既存呼び出しから見た入口として保つ。内部の非同期保存を `save_domain_for_publish` に寄せ、`expected`、保存対象の `Arc<SessionDocument>`、既存 `DomainSave` を一緒に返す。`finish_domain_publish` がこの組を受け、既存 `Publication` を返す。`Replaced` 分岐だけで、`Source::publish` 直前に同期 `FnOnce` を呼べるようにする。通常呼び出しは空の処理を渡す。
- **所属切替の入力**　移動適用時だけペインID、元・先のworkspace/tab ID、照合済みrun、発行済みの通知UUIDをHub内の値として作る。domainの `Change` やwireに通知の操作を持たせない。切替は各scopeが照合済みの段階で準備し、保存に入るまでに失敗を処理できるようUUIDの発行を済ませる。対象SlotはHubで保持し続ける。
- **TUIの復帰状態**　現在の `Viewer.pane_arrangement_pending` を単一の `layout_pending: Option<LayoutPending>` に置き換える。`Editing` は編集中と候補接続中を覆う。`AwaitingDraw` は期待証明、候補WSのepoch、表示する結果を持つ。期待証明は `Arrangement(ArrangementWitness)` と `Transfer(Expected)` の二つの具体的なvariantを持ち、`screen()` は既存の `ArrangementScreen` を返す。`Verify` の呼び出しだけはvariantごとの既存／新規Endpointに振り分ける。管理一般の型階層は追加しない。

## 処理フロー / シーケンス

### Hubでの保存と所属切替

1. `topology.rs::apply_change_inner` にLinuxの移動適用だけが渡す所属切替の値を追加する。既存 `apply_change_report` とfork／cleanupは空の値を渡す。移動は通常の直列Hub経路で実行し、fork側の `graph_io` による他jobの実行を挟まない。`Change` の通常の事前検査と `Publication` の報告を通す。
2. 保存段階には `Source::prepare_publish`、通常・operator・guard付きの既存保存の選択、テスト用の `before_domain_publish` を残す。保存が完了してからArcで保持した `Source`／`Clients` を使って同期のfinishへ入り、必要な場合だけ `&mut State` を取る切替処理を呼ぶ。`Replaced` 以外は従来の未保存・fault判定を通し、通知や権限に触れず戻る。
3. `Replaced` なら移動先用の通知・旧権限・graph状態を切り替え、全gateとmutexのguardを解放してから、同じ同期処理内で `Source::publish` を呼ぶ。ファイル置換後の後片付けが失敗した場合にも所属切替と公開を行う。公開できなければ既存どおり `clients.fault()`。旧権限を復活させず、実afterを検証できない限り結果不明として扱う。既存のSlot更新と `saved_result` の判定順序を保つ。

### 通知と保留中の処理

1. Hubで `Slot::revoke_prompt` を実行する。`NoticeState` 内では旧noticeのlive gateを閉じる操作の中で、消費前の種別・発生時刻・証拠への参照だけ取り出す。`WaitingNotice::write_and_retire` と同じgateを通るため、先に実書込みされた通知は新しく投影されない。live gateを離してから旧replyのweak gateを取り出し、reply mutexを離して閉じる。既に消費された通知の継続返信、旧emptyとremote-emptyも失効させる。
2. 旧live／reply gateのguardを解放してから完了証拠を扱う。既存の通知返信予約はproofと手入力のguardから旧notice側へ進むため、切替中に旧liveとproofを同時に取らない。`CompletionScope::publish` の通常の検査を通し、同一の稼働runと確認できた証拠の `retirement_changes` をproof gateの中で付け替える。proof gate、手入力世代のguard、短い `retirement_changes` mutexの順を保ち、元の手入力世代・時刻・期限を保持する。`started` かつ未確定のscopeは `completion_check` からdetachしてcancelし、旧flightの完了は `completion_settled` のポインタ一致で拒否する。未開始scopeとagent report／sessionは保持する。
3. 有効なペイロードだけを新しいUUID／gateで `NoticeState` に入れ、新旧のwatch世代を進める。タブだけの変更でも旧gateの失効を行い、同じworkspaceのwatchは同一として扱う。切替側のwatch世代更新は旧notice／replyとproofのguardを離した後に行う。`Source` の公開ロックを持つ間に通知gateを閉じない。公開後の通知lookupは新しいタブ・workspaceを使う。
4. 別workspaceへ移る場合は `forget_graph_run` を起点に観測と保留サンプリングを除き、触れるlinkのready・waiting・approvalを失効させる。履歴と配送済みturnを保つ。`refresh_graph_sampling` で現在の所有者が再採取できるようにする。`graph_observed` に届いた旧所属の応答は所属とrunの確認で早期に捨て、新しい観測に `None` を書き込まない。GraphWriteと既存の接続の認可は `Source` 公開後の現在の所属を検査する。

### Viewerでの復帰

1. 操作別EditorがOverlayと元の観測を持ち、選択・確認を処理する。境界を越える物理read・貼り付け・固定／SSHの拒否は `input.rs`／`interactive.rs` とViewerの既存境界に接続する。元の操作が候補の期待証明を選んだ後は同じ復帰関数に入る。Apply不明では予定Afterを選ぶ。
2. 既存 `reconcile_arrangement` と `finish_arrangement` から、候補を開く、`verify_arrangement_screen`、候補WSでのVerify、`display_tab_with_stopped`、最終描画と `FrameWitness` への照合を共有する。候補を描画する間は `Editing` を保ち、候補のepochを得て `AwaitingDraw` へ進む。候補へ切り替える際に保留を解除せず、旧scopeのReturnを残さない。停止選択は局所表示用。`active` とPTY入力は稼働runだけに使う。
3. 既存pending参照を `layout_pending` の単一状態へ移す。通常入力・マウス・ナビゲーション・再接続・他overlay・ACK起点の再開は一つの `layout_pending.is_some()` 判定を使う。通常loopから `AwaitingDraw` の候補だけを最終照合へ進める。描画の完了、settled、実ACK、保留イベントなし、同じepoch・画面、停止選択または現在の `FrameWitness` を既存の順序で確認する。最終描画後の照合まで単一pendingを保ち、解除してから `resume_input` を明示的に呼ぶ。終了キーは保留中も通す。

## 設計判断

- 保存と公開を挟む同期処理にすることで、確実に保存が行われなかった場合の通知・権限を維持できる。公開後に別jobで切り替えると、保存された新scopeと旧gateが並存する。既存の保存入口の分割だけで切替の所有をHubに残す。
- 操作別の証明はそれぞれの契約を保ち、Viewerで実際に入力を開く条件を一つにする。既存View型をネットワーク層へ移したり、同じ種類の入力停止フラグを追加したりする必要がなくなる。代替案と採用理由は決定記録にまとめた。[D3〜D8](decisions.md)

## tasks への申し送り

1. **domain／protocol／server**　移動の木と保護、private契約、両側の観測、Git照合、保存と所属切替を実装する。保存の未置換／置換後異常、旧replyやflight、新旧watch、graphとoperator、同じタブ内編集の回帰を限定試験に含める。状態と所有の変更に独立タスク点検を掛ける。
2. **TUI**　1の型と接続契約へ、入口・一覧・確認・停止選択を接続し、既存gateを共有する。同じ物理read、貼り付け、二段のVerify、ACK後の最終描画、固定／SSHと同タブ配置の回帰に独立タスク点検を掛ける。
3. **結合実TTY／利用手順**　固定した製品バイナリで実run／PID、完成VT、保存・通常再起動、応答喪失、新旧所属の観測をつなぐ。二つの通常入口と固定／実SSH、旧機能の関連スモーク、手順をまとめて全体点検へ渡す。3件を同じ利用フローのworkとして進める。[受け入れ基準と入力出所](design.md#受け入れ基準との対応)
