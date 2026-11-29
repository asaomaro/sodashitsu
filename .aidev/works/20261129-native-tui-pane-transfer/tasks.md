# タスク　通常TUIで既存のペインを別のタブへ移す

## 実装方針

既存ペインを別タブへ移し、同じ実行で作業を再開するまでを一つのworkとして扱う。サーバー契約、TUI、実TTYと利用手順の三タスクを同じworkに置き、結合結果を受け入れの単位とする。移植元の動作と差分は主担当が照合した調査結果に従う。[要件](requirements.md)・[調査結果](research.md)・[実装仕様](design.md)・[構造設計](architecture.md)

## 作業順序と依存関係

下の `依存:` に従う。Terra mediumが実装、証跡の文書準備と別コンテキストでの内部点検を担う。主担当が一次資料と依存の照合、実行検証、aidevの記録、チェックの更新、Git操作を担う。各タスクを検証し、必要な独立点検を終えてから主担当がコミットし、作業ブランチへpushする。[プロジェクト規約](../../../AGENTS.md)・[作業の分け方](decisions.md)

## リスク / 留意点

- Beginの局所選択と保存フォーカスを区別し、元・先双方の非表示runを候補選択中も照合する。新タブ／新分割のUUIDを準備時から適用・不明結果の照合まで保持する。worktreeは既存の固定照会を共用し、移動先の条件を確定時にも調べる。（research F1〜F5・F7〜F9・F13）
- 保存効果 `Replaced` の確認と `Source::publish` の間で、既存のrunとreportを保持しつつ所属に依存する状態を切り替える。旧noticeのlive・replyの各ロックを離してから物理証拠を扱い、遅いgraphの結果を現在の観測へ混ぜない。（research F9〜F12・F17）
- 更新の応答喪失と確実な未適用を区別する。元の状態が一度見えても受付済みの適用を否定できない。Applyは一回、実描画・ACK・最終照合の後に入力を戻す。停止状態の入力先はnullで、稼働先の明示選択を待つ。（research F14〜F16、design AC6・AC7・AC-I4・AC-I5）

## テスト方針

- 隔離state／HOMEと専用portを使う。主担当が既存release targetで `cargo fmt -- --check` と変更に関係する `cargo test --release --locked` を実行する。途中の型診断は同じtargetのrelease checkを使い、リンクを行う検証は編集終了後にまとめる。`cargo fmt --all` と別の全量target増設は避ける。ビルド対象は実行中の編集から固定し、関連スイートの重複実行を省く。
- 検証は利用者の経路またはその保証を破る競合・権限・保存の境界に絞る。実負対照では正例のバイナリと入力物を固定してから、対象の防御だけを変えた実バイナリで狙った観測が失敗することを確認する。変異ごとに変更した入力・ソースをすべて復元し、`cmp`・SHA-256・modeで照合して同じ固定正例を再実行する。変異対象と正負の生出力を残す。[回帰負対照の規約](../../conventions/regression-negative-control.md)
- codingで関連試験と実TTYの観測を終え、固定候補と証跡をtest工程へ引き継ぐ。正式な `aidev smoke` はT3のコード・手順を検証してコミットした後、test工程でそのコミット済み候補を作業フォルダ外のworktreeで起動して実行する。T3のチェックはコミット前の実TTY検証と証跡準備の完了を表し、正式スモークの合格はtestの承認条件とする。T3の試験・手順は全体点検 `cross` と最後の独立レビューで扱う。指摘の修正は差分を再点検する。
- 結合検証、独立最終レビューとstrict検査の完了後、主担当が履歴を保持してmainへmergeし、mainをpushする。受け入れ後は `T9.02.pane-management` の固定基準と重みで判定し、進捗JSON・Markdownと親台帳を同期する。`python3 scripts/migration-progress.py --check` と前回JSONの比較を行う。[進捗台帳](../../../docs/migration/progress.json)

## タスク

- [x] T1: ドメイン編集、private契約、サーバーの適用と所属切替を実装する
      対象: `crates/domain/src/operations.rs::{Edit,remove_leaf,split_leaf,remove_tab,set_focus}` と `validate.rs`、`crates/protocol/src/local_tui.rs`、`crates/server/src/runtime/{http.rs,http/pane_transfer.rs,panes/{mod,hub,topology,pane_management,pane_transfer,source,notifications,graph_sampling,graph_delivery}.rs}`、`git_history/graph_identity.rs::{Probe,query}` と `panes/graph_worktrees.rs`、`panes/operator_jobs.rs::operator_location_slot`、`panes/graph_delivery/authority.rs::GraphWrite`、`crates/server/src/runtime/bridge/local_tui/tests.rs` と移動の契約試験 / 根拠: research A1–A5、A7、architecture「Hubでの保存と所属切替」「通知と保留中の処理」
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9
  - 内部Editとローカル専用HTTPを結び、元・先の木、保護されたapp／view、親の整理とフォーカスを確認する。公開の構造Editやリモート導線からの移動要求、無効grant、必須フィールドの欠落を拒否し、64件上限と最悪形の128KiBを契約試験で観測する。共有する保存・照合が既存の配置・管理を保つことも確認する。
  - 元と全候補の開始時点、選んだ先の全端末slot、予約ID、元／候補grantを照合し、PrepareとApplyで同じ予定を作る。異なるworktree、HEAD未作成、非Git同一／別cwd、片方だけGit、位置変更と判定不能を、隔離したGit・構成fixtureで検証する。局所選択と保存フォーカスの差、非表示run交代、失効grantの場合に変更が起きないことを確認する。
  - 置換前に通知・権限を保持し、置換済みなら公開直前に切り替える。保存未置換と置換後のエラー、受付後切断、同じ予定の競合、旧返信・完了flight・graph観測の遅延、新旧watchとreportの継続を、既存のサーバーfixtureと実PTYで検証する。新旧所属の操作と通知を実際に取得して照合する。実行所有・保存・権限とプロトコルを扱うため独立 `taskcheck` を掛ける。

- [ ] T2: TUIの入口、移動の一覧と確認、共有する入力復帰を実装する
      対象: `crates/tui/src/{input.rs,interactive.rs,connection.rs,view/tab.rs}` のprefix・物理入力・制限scope・本文上限・入力再開、`connection/{tab,pane_transfer}.rs` の `arrangement_screen`／`verify_arrangement_screen` とprivate通信、`view/tab/{machine,pane_arrangement,pane_transfer,layout_restore}.rs` の候補表示と復帰 / 根拠: research A2、A6、A7、architecture「Viewerでの復帰」
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - `Ctrl+B M`、種別と候補のスクロール、準備結果の表示、独立した物理readの `y`、取消をつなぐ。同名・UUID先頭の重複、候補なし・無効、短い画面とリサイズ、Enterの段階遷移、固定／SSHの同じreadの通常入力を試す。
  - 同タブ配置と移動で `layout_pending` と候補復帰を共用する。元を保持し、確実な未適用はBefore、成功・不明は予定Afterを候補WSで照合する。停止選択は `input:null` のまま表示し、明示的な稼働選択まで通常入力から除外する。Verify中のscope／run変更や応答不明で、安全終了または照合済み復帰を観測する。
  - 画面の実描画、候補ACK、最終Verify、最後の `FrameWitness` 確定まで入力を閉じる。同じreadの後続、cancel待ち、mouse、分割paste、ACK前後、最後の描画中のbyteを観測し、復帰後のfresh入力と区別する。共有gateの既存配置操作と終了キーの回帰を確認する。通常入力の権限・描画／接続の順序を扱うため独立 `taskcheck` を掛ける。

- [ ] T3: 実TTYの結合検証、正式スモーク入口、利用手順と受入証跡を整える
      対象: `scripts/smoke_terminal_pane_transfer.py`（新設）、`scripts/smoke_terminal_pane_{arrangement,management}.py` の既存起動fixture・`OrdinalTap`・固定／実SSH、`scripts/smoke_terminal_workspace_management.py::one_outer_read`、`scripts/smoke` と `.aidev/config.yml::smokeCommands`、`docs/tui.md` / 根拠: research A7、architecture「tasks への申し送り」
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 引数なし・絶対state dirでキーだけを使い、既存／新規タブ、同一／別workspaceで元の実行を移す。完成VT、保存、UUIDとstatusのrun／PID、実ACKとfresh receiptを同じシナリオで照合する。空の元タブと元workspace、他タブが残る場合、新しいタブが同じ親を残す場合、短い画面の末尾、停止選択と通常再起動を観測する。
  - 実TTYとHTTP／WS tapで、保護理由、古い画面、適用後の応答喪失、候補の `pane_confirm` と実ACK、最終照合を保留した入力、取消と複合readを照合する。受付後切断と新旧watch／保持中処理の詳細はT1の証跡を対応付ける。固定tab／pane・登録SSH先で管理要求がゼロで同じreadの通常入力が届くことを確認し、同タブ配置・既存管理と選択の関連スモークを実行する。
  - 使い方と制限を `docs/tui.md` に記載し、固定候補の製品バイナリ、隔離環境、各ACの観測結果をtest工程へ渡す。コミット後のtest工程で行う正式な外部worktree起動へ、固定候補と実行手順を引き継ぐ。試験と手順の差分は `cross` と独立最終レビューで点検する。
