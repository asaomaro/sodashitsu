# 事前調査: 個別ペインの改名・終了

## 調査の問いと方法

対象選択、nullable名、最後のpaneの親削除、残る同runの証明、既存Returnとの整合、固定scopeの案内、進捗の残り範囲を調べた。主担当が固定TS参照commit `176b20258b2082fa92b70abebc07e08e3023caef` とRustの製品基点 `033184eb3b08d425137a2199e15a3d230d214942` の実物を直読した。一次照合を独立点検へ委譲していない。外部の新ライブラリは必要なく、Web検索を根拠にしない。ソースのSHAはevidence/research-sources.json。

## 事実

| ID | 一次資料 / アンカー | 読んで確認した事実 |
|---|---|---|
| F1 | TS `packages/tui/src/actions/TuiDispatcher.ts::{beginRenamePane,renamePaneById,confirmRenamePane}` | 編集は現在の明示labelを初期値にし、trim後の空文字はnullとしてpane.renameへ送る。tabの空欄拒否とは異なる。 |
| F2 | 同 `closePaneById/confirmClose`、テスト `TuiDispatcher.test.ts` | busyなら確認、非busyなら直接終了。Rustの既存tab/workspaceの常時単独y確認を安全の規範とし、busy推測や設定を新設しない。 |
| F3 | TS `surface/methods/pane.ts`、protocol/messages.ts:482-489 | pane.closeはpaneId、pane.renameはpaneId+nullable labelでSessionServiceへ渡す。既存TSのワイヤー形式をRustへ互換移植する必要はない。 |
| F4 | TS `session/SessionModel.ts::{closePane,renamePane}` とService同名 | paneの葉削除、最後はtab削除へ連鎖、通常は先頭の葉へ焦点、zoom解除。編集paneの特別な復帰は別経路。TS ServiceのrecreateIfEmptyは現行Rustの自然終了規範へ持ち込まない。 |
| F5 | TS docs/tui.md:145-153、Rust input.rsのprefix match | TSはprefix+Pで改名、xで終了。Rustの現prefix割当てにはP/xがなく、N/W/D/c/,/&/z/v/-や既存方向キーを維持して追加できる。 |
| F6 | Rust domain/model.rs::Pane、operations.rs::{Edit::RenamePane,Edit::ClosePane,remove_tab,repair_focus} | 名は必須nullable Option<String>。両Editは実装済み。複数paneでは一枚だけ削除・Tab viewのanchor修正・focus補修・zoom解除。最後はtab、さらにworkspaceも空なら削除。新しいdomainアルゴリズムは不要。 |
| F7 | server panes/topology.rs::{plan_edit,apply_change_report,protected} | app/viewの保護、全removedの停止・保存/公開・slot回収を共用する。最後のterminal paneがviewのanchorである場合はprotected差分が拒否し得るので、消失扱いで成功を捏造しない。適用後の失敗は結果不明にする共有分類を維持する。 |
| F8 | panes/tab_management.rs::validate_management_focus、hub.rs::terminal_tab_digest | scope/layout/可視run集合とgrantをactorで照合する。停止した全可視runは空集合として検証できる。layout digestはlabelを含まない。これだけでは背景runや親tab集合の交代までは証明しない。 |
| F9 | panes/workspace_management.rs::prepare_workspace とhttp/workspace_management.rs | actorの同じ読取りで対象workspaceの全saved構成、全子slot/run/active、global focus（None含む）、workspace数を確認digestへ固定し、確定時に再照合する既存素材。pane版は親の連鎖削除の影響が変わらないことも必要。汎用フレームワークへの大改造は不要。 |
| F10 | tui connection/tab.rs::{TabSelection,TabRestore,verify_restore_parts,read_tab_state,receive} | selectionはscope/layout/zoom/terminal集合、restoreは可視Target全体とactive。単純な接続し直しは新しいrunを取得できてしまう。pane終了後はレイアウトが変わるので旧restoreをそのまま検証しても成功しない。意図した一枚削除後のlayoutと、元から存続するrunの証明を別に作る必要がある。 |
| F11 | view/tab.rs::{pane_heading_text,display_tab}、connection/tab.rs::receive state_changed | 現pane見出しは短UUIDとactive/terminal/stopped/appで、明示labelを表示しない。接続もtab/workspace名しか保有・MetadataChanged比較していない。改名を利用者が見て分かるにはpane labelをstateから読み、名前だけでlayout/runを更新せず再描画する結線が必要。 |
| F12 | view/tab/{tab_management,workspace_management}.rs のfinish/recover、view/tab.rs::display_tab | tab_returnは子tab、workspace_returnは子workspaceに結び付く。同scopeでの再描画は保持し、別scopeで破棄する。最後のpaneはどちらの親も消し得るため両Returnの優先と寿命が設計点。同一UUIDの新runへ接続しただけで復帰済みとしない。 |
| F13 | view.rs::{run_target,Controls::handle_outer,paint}、view/tab.rs::Signals::handle_outer、interactive.rs::read | 通常workspace-tabだけ管理を有効化。固定tab/遠隔はSignalsが優先案内を描く。固定paneの単一viewでは現在TabManagementを無視するため、新P/xの理由表示はview.rs側にも必要。noticeは先頭見出しへ描ける。拒否時の同read通常入力を落とさない入力順にも注意。 |
| F14 | scripts/smoke_terminal_workspace_management.py::{run_case,last_case,stale_parent_case}、private bridge tests/workspace_management.rs | 完成VT、実PTY/PID、lost200 response、pane_confirm保留、last自然終了、元run交代、実SSH拒否の素材が揃う。追加はpane単位の対象・残るrun/layout・nullable名の再起動を観測し、全workspaceを閉じる試験と取り違えない。 |
| F15 | docs/migration/progress.json::T9.02.pane-management、固定TS docsのpane操作表 | 固定1/36は残る個別paneの構造編集であり、TSには入替え・resizeや別tab移動の操作もある。本workは改名/終了の利用経路を受入可能にするが、残るレイアウト編集を含めてこの段階全体をacceptedにはしない。定義/重みは据え置く。 |

### F16: 停止対象の選択と証明の追加照合

`view/tab.rs::{focus_next,focus_direction}` はrunning paneだけを巡回・方向選択する。`validate_management_focus` はnonemptyな可視live集合に選択paneが無い要求を拒否するため、既存の空run受理だけで「live siblingがある停止paneも自由に選べる」とは言えない。pane専用の停止選択を許す場合は、実画面上の選択、focused/zoomed位置、当該slotが非activeであることと他の可視run集合を同時に証明し、既存tab/workspace入口の許容を広げない。全停止または停止paneだけの表示では既存の空run証明を使える。キーだけで選択できる範囲と停止時の理由表示をdesignで明示する。

### F17: 共通管理経路の504と応答サイズ

rootが `http.rs::bounded_body` を直読し、本文読取り5秒とnext.runのhandler10秒の両方が504になることを確認した。`panes/mod.rs::Handle::call` は認証済みjobをキューへ所有移転してreplyを待ち、HTTP側が待つのをやめても `hub.rs::authenticated_job` はexecuteを完結する。一方、`tui/connection/{tab_management,workspace_management}.rs::classify` は非専用bodyの504をAdmissionRejectedとしており、受付済みの可能性がある更新を確実な受付拒否に分類してしまう。両classifierを結果不明へ揃える修正をTUIタスクに含める。

`connection.rs::bounded_body` はSTATUS_BYTES=8192、workspace管理もこれを呼ぶが、workspaceの正当なcontext labelは16 KiBでprivate上限は128 KiB。新paneの専用128 KiB読取りと同じ小さな上限指定helperを用い、workspaceもprivate上限で読む。通常statusの8 KiBは維持し、上限を無条件に緩めない。既存の正当な長名contextの読取りと、通常status/私有管理それぞれの超過拒否を検証する。

## UIの規範と採る方向

TS dispatcherと現Rust tab/workspaceの2実装を比較した。開く→現在値の編集→Enter、Escape/Ctrl+C取消、更新中の入力所有という既存パターンを使う。終了はRustの常時単独y、n/Escape/Ctrl+C取消、Enter/paste/mouseは確定不可を採る。TSのprefix+P/xは空いており、マウスなしで利用者が既存の分割と方向選択に続けて使える。名前より短UUIDと操作状態を先に表示し、名前が長くても終了対象を隠さない。親tab/workspace/TUIの終了は事前に短い行で予告する。

## 設計へ引き継ぐ判断と注意

- 専用のboundedなinspect/rename/close契約を使い、現domain Editとactor適用・結果分類を再利用する。親連鎖の影響と名前/対象を確認後に差し替えず、更新は一回だけ。
- renameのnullable名とstate_changedの描画結線を含める。空白のみの編集はTSと同様にtrimして消去へ正規化するが、他の既存APIの保存形式を変更しない。
- 残るtabでは元のrun集合から対象だけを除き、domainの意図したlayout/zoom/focusと照合する。親削除で既存Returnへ戻る場合にも、その保存された同runの証明を保持する。最新focusのUUIDだけで新runへの入力を開かない。
- inspect前/確認中の変更と、accepted後の自分のstate_changedは同じ取消扱いにしない。後者は結果と最新構成を照合し、失敗・不明を案内し、証明不能なら現在IDを示して安全終了する。
- 停止paneは空runの証明を使用し、改名/終了のために再起動しない。表示上の選択と実際の更新対象の一致を明示する。
- app所有保護と停止後失敗は共通経路を尊重し、直接注入した検証とソース照合で閉じた範囲を区別する。

## 実装アンカー

- サーバー契約/actor: protocol/local_tui.rs、http/{mod相当のhttp.rs,tab_management.rs,workspace_management.rs}、panes/{mod,hub,tab_management,workspace_management,topology}.rs、bridge/local_tui/tests。domainの新規アルゴリズムは不要、既存Editの試験補強を必要範囲だけ行う。
- TUI: input.rs/interactive.rs、connection/tab.rsと新分類module、view/tab.rsと新pane管理module、既存draft、固定paneのview.rs。
- 結合観測: scripts/smoke、既存workspace fixture/LocalTap/VT観測、docs/tui.md。名前つき/消去後の再起動、複数paneの一枚だけのPID回収、最後の親連鎖、Return原点run交代を追加する。

## 未検証と制約

調査時点で新操作は未実装。単一viewの拒否、nullable名の完成見出し、意図したlayout変化後の元run入力、最後の親連鎖を実測で受け入れる。実サービス・他OSでの検証、全障害の物理注入、未対応のレイアウト編集は完了扱いにしない。
