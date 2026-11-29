# タスク　通常TUIで同じタブのペイン配置を調整する

## 実装方針

同じタブ内の配置変更と入力復帰を一つの利用経路として届ける。ドメイン・サーバーの契約、TUI、実TTYと操作手順の三つを、同じwork内で検証して積み上げる。三つを結合して利用可否を判断するため、子workは作らない。別タブ／別workspaceへの移動は後続の利用経路であり、今回の完了による `T9.02.pane-management` の1/36の加算はない。 [実装仕様](design.md)・[構造設計](architecture.md)

## 作業順序と依存関係

下の `依存:` に従う。実装準備はTerra、一次資料・依存の照合、実行検証、aidevの記録、コミット・pushは主担当が担う。状態・保存・契約・入力を扱う変更は、実装したコンテキストと別のTerraで点検する。各タスクを検証して、該当する独立点検を終えてから主担当が進捗を記録する。

## リスク / 留意点

- 画面の選択、保存フォーカス、実際の入力先を別に扱う。Beginで同一タブの全端末runを確定し、候補選択中の非可視run交代をPrepare・Applyで検知する。辺移動のsplit UUIDは準備時に確定し、不明結果の照合まで同じ値を使う。
- 描画完了、実runのACK、最終Verify、再描画の順を守る。HTTPの受付前保留、アクター受付後の保存保留、適用後の応答喪失を区別し、結果不明に対するApplyの自動再送を防ぐ。
- テスト・作業は隔離stateと専用ポートで行う。元リポジトリ・固定参照・稼働中のサービスや実stateは検証に使用しない。既存release targetを再利用する。

## テスト方針

- 主担当が `cargo fmt -- --check` と `cargo test --release --locked` の変更関連範囲を実行する。共用slot観測や入力経路に変更が及ぶ範囲で既存のペイン改名／終了、タブ／workspace管理、分割・方向・拡大を回帰確認する。工程間で全体スイートを重複実行しない。
- 負対照は回帰修正や共有gate等で既存挙動が実際に退行し得る箇所に絞る。主担当が固定正例binaryを保存し、目的のassertionが実変異で失敗することを観測する。生出力を残し、次の変異の前にソースを復元して実 `cmp`・SHA・modeで照合し、同じ保存正例を再実行する。 [回帰負対照の規約](../../conventions/regression-negative-control.md)
- 実TTYの検証はcoding中に結果まで確認する。同一pane/runのstatus PID・完成VT・ACK・fresh receipt、保存、要求数、TTYの復元を証跡に残す。正式スモークはコミット済みの固定候補を作業フォルダ外のworktreeで起動し、隔離state／portで実行する。主担当は結果と固定候補の識別情報をtest工程へ引き継ぐ。

## タスク

- [x] T1: ドメインの木編集、privateの通信契約、ペインアクターを実装する
      対象: `crates/domain/{src/operations.rs,src/lib.rs,tests/operations.rs}` の `Edit/plan/nearest_parent_split`、`crates/protocol/src/local_tui.rs`、`crates/server/src/runtime/{http.rs,http/pane_arrangement.rs,panes/{mod,hub,topology,pane_management,pane_arrangement}.rs}`、`crates/server/src/runtime/bridge/local_tui/tests.rs` と `tests/pane_arrangement.rs`（新設） / 根拠: research A1–A3、A6、architecture「コンポーネント / モジュール」
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  - 入替え・辺移動・置換の内部Editを追加し、直近親の境界調整と既存 `ResizeSplit` を結ぶ。三つ以上の葉、四方向、分割IDの衝突、片側の畳み込み、置換対象だけの回収、全存続UUID/run、app/view保護を検証する。公開の汎用Editが追加variantを拒否することを確認する。
  - Beginの完全なbefore、Prepareの開始状態再照合、Applyの同一計画再計算、候補WSからのVerifyを結ぶ。共有するslot観測は既存改名／終了の証明契約を保つ。非可視runを候補選択中と計画後に差し替え、フォーカス・木の競合、別grantや無効な予定after、同beforeの並行Applyを検証する。
  - local限定、型と必須nullable、128 KiB上限と64件の有界表示名、無許可・不正入力の分類を実HTTPで確認する。 `pause_next_domain_save` で受付済みの保存を保留してcallerを切断し、一回の保存と元runの存続を確認する。独立taskcheckを掛ける。

- [x] T2: TUIの配置操作と、描画・ACK後の入力復帰を実装する
      対象: `crates/tui/src/{input,interactive,view,connection}.rs` のdecoder・物理入力・固定ペイン分岐・本文上限、`view/tab.rs::{is_boundary,display_tab,resume_input,publish_frame}`、`view/tab/pane_arrangement.rs`（新設）、`connection/tab.rs::TabConnection`、`connection/pane_arrangement.rs`（新設） / 根拠: research A3–A6、architecture「処理フロー / シーケンス」
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - `Ctrl+B A`、操作・相手・方向選択、比率の下書きと異軸／限界表示、確認・取消を結ぶ。物理的な単独 `y`、phaseをまたぐ複合read・貼り付け・マウスの隔離、規格外の確定入力、固定／遠隔の同一read通常入力を検証する。
  - 応答分類と復帰先の照合を結ぶ。元の選択と保存focus、停止選択とnullable入力先を別に持ち、Beginからの元runを候補runで上書きしない。通信10秒・描画ACK待ち20秒、取消／拒否のbefore、成功／不明のafter、再送ゼロ、停止源から可視liveが現れた場合のナビゲーションのみの復帰を検証する。
  - pre-ACK、post-ACKの最終Verify待ち、最後のredrawまでgateが閉じること、FrameWitnessと `resume_input` の順序、証明不能時の安全終了を検証する。既存の共有入力経路の回帰も対象にし、独立taskcheckを掛ける。

- [x] T3: 実TTYの結合検証、固定候補のスモーク入口、利用手順を整備する
      対象: `scripts/smoke_terminal_pane_arrangement.py`（新設）、`scripts/smoke_terminal_pane_management.py::{selected_receipt,launch_split,gates,fixed,remote}`、`smoke_terminal_workspace_management.py::one_outer_read`、`smoke_terminal_agent_fork.py::LocalTap`、`scripts/smoke` の `--tui-pane-arrangement` と `.aidev/config.yml::smokeCommands`、`docs/tui.md` / 根拠: research A7、architecture「tasks への申し送り」
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 隔離HOME/XDGの引数なしと、絶対state dir指定で、四操作を利用者のキーだけで通す。完成VTで位置・境界・選択、同一pane IDのstatusでrun/PID、ACKとfresh receiptで入力先を観測する。確認した相手UUIDのstatusから置換対象PIDを取得し、そのPIDのみの回収を確認する。通常再起動後の配置・比率・生存UUIDを照合する。
  - 保存focusと異なる局所選択、拡大と停止選択、64ペインのタブで末尾の相手へ届くこと、非可視run交代、競合でのTTY復元、実SSH／固定タブ／固定ペインでの理由・更新要求ゼロ・同readの通常入力を確認する。
  - 適用済み200の応答を失わせ、Applyが一回で終わり、予定afterに一致した候補だけへ戻ることを観測する。候補pane/runを固定し、ACK前は `pane_confirm` を、ACK後は最終Verifyの応答を保留して入力を注入する。分割貼り付け、取消時の残入力、最終Verifyとfresh receiptを分けて記録する。受付後切断と保存所有の証拠はT1から引き継ぐ。
  - coding中に実TTY検証まで実行して証拠をそろえる。主担当が外部worktreeの固定候補で正式スモークを実行し、test工程へ証跡を引き継ぐ。fixture・スモーク入口・手順はcrossと最後の独立レビューで点検する。
