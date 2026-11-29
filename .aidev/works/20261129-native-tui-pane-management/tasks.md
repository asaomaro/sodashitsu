# タスク — 通常TUIで選択したペインを改名・終了する

## 実装方針

改名・消去から終了と復帰までを同じworkに置く。[実装仕様](design.md) の契約をactor側で確定し、TUIで消費し、実TTYで結合する。入替え・分割比率・別tab/workspace移動は対象外。本workの結果だけで `T9.02.pane-management` 全体を受入済みにせず、固定の進捗定義・重みを使う（research F15）。

## 作業順序と依存関係

下の `依存:` に従う。型と証明のproducer、TUIでのconsumer、実TTYの順に検証し、主担当が各タスクの検証と必要な独立点検の後に個別コミット・pushする。

## リスク / 留意点

- 選択paneと保存focusを別々に扱う。actorは計画済みlayoutと元のrunを固定し、TUIが再接続で見つけたrunへの差替えを防ぐ。D7〜D9の入力解放例外、appのみ残る場合、UUID整列、送信前の正規化済み要求名、固定の観測scopeと実在workspace集合の区別を実装点検と最終レビューで確認する。
- 主担当が一次source・依存、実装、Cargo検証、チェック欄、state/metrics、コミットを担当する。state/metricsの記録は `./scripts/aidev` を使う。アンカー付きタスクで記載外の場所を再探索した場合だけ、主担当がcodingで `unplanned_lookups` を計数する。
- 明示fixture・隔離state・専用portを使う。共有release targetで `cargo test --release --locked` の関連範囲と `cargo fmt -- --check` を実施する。debugビルド、Webビルド、Node依存追加、元repo・固定参照・稼働サービスを使う検証は範囲外。

## テスト方針

- 負対照は実テストの同一assertionで確認する。T1では生存runの同一性をhashから除く変更を実装箇所へ入れ、同じpane UUIDの非可視run交代を許すと照合テストが落ちることを確認する。T2では入力gateを外してACK前またはACK後の最終verify前に入力が通る退行を捕まえる。
- F17の回帰は既存tab/workspace各classifierで504を受付拒否へ戻す変更を個別に試し、実分類のテストが落ちることを確かめる。workspace専用の受信上限を通常8 KiBに戻す負対照は実HTTPクライアントで行い、正当な8 KiB超contextの読取りが落ちることを確かめる。正例ではprivate 128 KiB超過および通常status 8 KiB超過が拒否されることも観測する。
- 各負対照の前に正例テストbinary、そのSHA、変更するソースの全バイト・SHA・modeを保存する。該当箇所だけを変えて同じrelease targetで対象を再ビルドし、失敗の生出力を証跡に残す。毎回復元し、実際に `cmp`・SHA・modeで一致を確認し、保存した同一正例binaryの成功を確認してから次の変異へ進む。（.aidev/conventions/regression-negative-control.md）
- 実TTYは操作ごとに完成VT・実PTY入出力/PID・stateを観測する。fixtureの補助接続は前提の準備とサーバー状態確認に使う。完成表示や準備完了は利用側の観測を待つ。（.aidev/conventions/e2e-observe-browser.md の観測原則）
- コミット済み候補を外部worktreeで固定し、T3の結合smokeと既存tab/workspace管理、split・方向/タブ移動・zoomの関連smokeを一度ずつ実行する。関連Rust検証と結合確認を再利用し、全Cargoスイートを工程ごとに繰り返さない。

## タスク

- [x] T1: private pane契約とactorを結線し、server/domainで更新と証明を検証する
      対象: `crates/protocol/src/local_tui.rs` の管理型、`crates/server/src/runtime/http.rs::{local_terminal_router,receive_body}` と `http/pane_management.rs`（追加）、`panes/{mod,hub,pane_management}.rs`（pane管理module追加）・`panes/tab_management.rs::validate_management_focus`・`panes/topology.rs::{plan_edit,apply_change_report}`、`crates/domain/src/operations.rs::{Edit::RenamePane,Edit::ClosePane}`、`crates/server/src/runtime/bridge/local_tui/tests/{workspace_management,pane_management}.rs`（pane試験追加） / 根拠: research F6–F10, F14, F16–F17
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I4
  - inspect/rename/close/verifyを実装し、更新前の証明、計画済みafter、親への影響と非可視run束縛、OriginHints、同期した保存/回収、受付後の所有を検証する。
  - 認証・private範囲・型/nullable・本文制限・停止slot・親cascade・app/view保護を対象にする。競合の無変更、受付後切断の一回の適用、停止後の結果不明、通常保存の明示名とnullを検証する。独立taskcheckあり。

- [x] T2: TUIのキー・表示・更新分類・証明済み復帰を実装し、入力境界を検証する
      対象: `crates/tui/src/{input,interactive,view}.rs` のdecoder、`Interactive::read`、`Controls::handle_outer` と `paint`、`view/tab.rs::{focus_next,display_tab,resume_input,pane_heading_text}` と `view/tab/pane_management.rs`（追加）、`view/tab/{tab_management,workspace_management}.rs::Return` と既存draft、`connection/tab.rs::{TabRestore,read_tab_state,open_tab,receive}` と `connection/pane_management.rs`（追加）、`connection.rs::bounded_body`、`connection/{tab_management,workspace_management}.rs::classify`、`crates/protocol/src/local_tui.rs` のT1データ型（必要な純粋比較用deriveのみ、wire不変更） / 根拠: research F1–F2, F5, F8, F10–F13, F16–F17
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - UTF-8 draft・確認・無害化表示・pane labelの `MetadataChanged` を結線する。遠隔、固定tab、固定paneは理由を示し、同readの通常入力の順序を維持する。
  - 保存Return、context前の無送信例外、元run/layout、描画済みTarget、ACK、最終verifyと入力gateを結線する。通知と応答の前後関係、不明時の再送ゼロ、取消・同read・分割pasteの隔離を検証する。
  - F17の既存2分類器の504とworkspace応答の読取り上限を修正する。型/表示/接続/入力の単体および実HTTPクライアント試験と負対照を通す。独立taskcheckあり。

- [x] T3: 実TTYの結合fixture、smoke入口と操作手順を整備する
      対象: `scripts/smoke_terminal_pane_management.py`（追加）、`scripts/smoke_terminal_workspace_management.py::{one_outer_read,run_case,last_case,exceptional_case,stale_parent_case,fixed_case,remote_case}` のfixture / LocalTap / VT、`scripts/smoke` の既存 `--tui-workspace-management` を参考に追加する `--tui-pane-management` 固定binary入口、`.aidev/config.yml::smokeCommands` の同入口追加、`docs/tui.md` の「同じタブのペインを巡回する」「タブ内の端末を並べて見る」 / 根拠: research F5, F10–F17
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 隔離HOME/XDG stateで引数なしの `soda` と `soda --state-dir /absolute/fixture-state` の両方を起動し、`prefix+Tab` で保存focusと違うpaneも選び、日本語名の保存・消去それぞれを再起動後に観測する。単独の確認でそのPIDだけ回収し、存続するrunへfresh入力を届ける。
  - 停止全pane・zoom・最後のpaneの親連鎖、Returnの良否、古い親focus・同UUIDの新run、appのみ残る場合、真の残存ゼロと外側TTY復元を確認する。最終終了は予定afterと最新stateの実在workspace集合を照合する。
  - 確認画面でEnter・paste・mouse・同readの複合キーによる終了がないこと、Escape/Ctrl+C/nの取消、draft破棄と前後の入力隔離を完成VTと実PTYで確認する。
  - 受付後切断・保存保留後の完了はT1の実private actor試験、利用側の適用済みlost 200と送信前遅延は実TTYで分けて確認し、beforeへの誤復帰と再送を検知する（D17）。LocalTapのpane_confirmを上流へ送る前に保留してACK未到着を確認する経路と、ACK後の最終verify応答保留の両方で隔離を観測し、実SSHおよび固定tab/paneのnoticeと要求ゼロを観測する。
  - 別worktreeでは固定候補と絶対logdirの環境変数を指定し `./scripts/smoke --tui-pane-management` を正式aidev smokeから呼ぶ。rootが一時的なsmoke対象選択を元configへ実cmp/SHA/modeで戻し、同じケースを重複加算しない。fixture・利用手順と結合入口の変更をcrossとfresh finalで点検する。個別taskcheckはT1、T2に掛ける。
