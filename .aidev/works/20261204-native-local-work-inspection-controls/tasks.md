# タスク：通常CLI・TUIでPJの規約とスキルを参照する

## 実装方針

規約・スキル候補の取得、本文・付属資料の読取り、元の端末への復帰を一つのworkで受け入れる。通常CLI、通常TUI、同一配布pairの結合検証と手順の3タスクで進める。両クライアントは既存の通常認証と参照DTOを共有し、同じ私有PJと通常セッションで結合する。[要件](requirements.md) [設計](design.md) [調査](research.md)

## 作業順序と依存関係

下の `依存:` に従う。通常CLIとTUIの接続先は既存のHTTP契約で確定している。rootは番号順に進め、各タスクの検証と必要な点検の後にコミットして作業ブランチへpushする。

Terra mediumの担当は担当範囲の実装・試験準備を行い、差分・予定の実行コマンド・狙った観測を返してSTOPする。rootは固定TS・現行Rust・依存の一次照合、実行、工程記録・承認・チェック更新・台帳・Gitを所有する。実行前に編集担当のSTOPを確認してsourceを固定し、同じ実行の間は編集を止める。独立点検には文書や差分と検証証拠を渡す。[一次照合](primary-notes.md) [PJ規約](../../../AGENTS.md)

## リスク / 留意点

- サーバーのPJ専用epochとcatalogueの寿命、TUIの問い合わせ中だけ比較するglobal source revision、画面が保持するowner・intent・期限を、それぞれ設計どおり扱う。TUIの後stampと適用条件に加え、通常CLIは要求と共有DTOの相関を検証する。CLIの原文とTUIの安全な描画は観測箇所を分ける。
- T1は通常認証・厳密な応答相関、T2は画面と実runの所有・取消・入力復帰について、各差分の独立 `taskcheck` を行う。T3は全体の `cross` で、両入口・fixture・手順・ヘルプの整合を点検する。製品修正が出たときは該当タスクへ戻して差分を再点検し、変更を含む配布pairを固定して関連検証を行う。

## テスト方針

- rootが既存release targetを使って `cargo test --release --locked`、配布ビルド、`cargo fmt -- --check` を実行する。私有HOME・state・資格・ポート・namespace、実外TTYと内PTYを使う。固定system root `/etc/codex/skills` が実在する環境ではfixtureを停止する。HTTP、通常実プロセス、製品の判定処理の観測で対象範囲を検証し、同じ差分の全体テストを重複実行しない。
- 負対照前に正常の `soda` / `sodactl` pairと関係する正例テストバイナリーを保存する。rootは固定したsource・配布binary・試験入力のパス、SHA、modeとHEADを記録し、変異時だけ狙った箇所を変更して必要な実バイナリーを同じrelease targetで再構築する。意図したassertの失敗と終了コード（対象Rustテストでは101）、生出力を記録する。元のbytesとmodeに復元し、source照合後に保存済みの同じ正例で同じ観測を再実行する。[負対照の規約](../../conventions/regression-negative-control.md)
- CLIの負対照は妥当な通常要求へ、型・SHAは妥当で対象だけ異なる成功応答を返す。該当相関だけを外した実CLIで、成功stdoutを出さないassertの失敗を確認する。TUIの負対照は実際の適用判定を一箇所だけ外し、対応する現在性の証拠だけが変わった前提と保留中の妥当な成功応答を与える。その判定を外すと古い本文の採用を検出できることを確認する。別の拒否やfixtureの待機失敗で止まった実行は、対象の負対照として数えない。
- T3で専用smoke入口と通常起動の試行を揃える。正式試験は、確定した同一配布pairでコミット済み別worktreeから `./scripts/aidev smoke` を実行し、source・試験入力・pairとHEADを前後で照合する。全体の `cross`、freshな独立最終レビューと必要な修正再レビュー、strict検査の後、rootが履歴を保持してmainへ統合・pushする。親台帳と進捗JSON・生成Markdownを受入範囲に合わせて同期し、`python3 scripts/migration-progress.py --check` と前回JSON比較を記録する。

## タスク

- [ ] T1: 通常CLIで一覧と選んだ本文・資料を別コマンドで参照する
      対象: `crates/sodactl/src/workspace.rs::run`、`workspace/reference.rs`（新設）、`machines.rs::Server::{connect,request}`、`client.rs::{http,server,option_pairs,response_bytes}`、`crates/sodactl/Cargo.toml` の既存path依存と `Cargo.lock` の当該既存path依存行、`crates/sodactl/tests/work_reference_cli.rs`（新設）、`crates/work-inspection/src/{contract,codec,limits}.rs` の `InspectRequest/Reply`・`ReadRequest/Reply`、`crates/server/src/runtime/http/work.rs::error_parts`。根拠は research A1–A3・A6・A13、primary P2–P8・P13・P18–P19
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5

  - `workspace reference list/read` を通常経路に結線する。明示したUUID・kind・相対パスと省略時のnull、通常session、URL/CA、有界HTTPと厳密なDTOを扱う。listのworkspace/kindとreadのcatalogue/item/path・原文SHAを検証する。listはstdout採用直前のUTCで期限を確認し、経過済みなら `unobserved/catalogue_expired`・終了1とする。成功時は端末制御をエスケープした一行JSONを上限内で出力する。既存のサーバーで拒否する現在性と、CLIで検査する応答相関を設計どおり処理する。
  - 私有HTTP fixtureで正例と相関外の妥当な応答、HTTP・DTO異常、認証/対象/期限の各拒否を実CLIに与え、出力stream・有限phase/code・終了コードを確認する。原文のCRLF/TAB・UTF-8/SHAをJSONデコード後に確認する。応答を保留してSIGINTを送り、非成功終了・成功stdoutなし・要求一回を観測する。

- [ ] T2: 通常TUIで参照を一巡し、描画ACKを待って元の端末へ戻る
      対象: `crates/tui/src/{input.rs,input/extended.rs,interactive.rs,view.rs}` の `Action`・`Overlay`・`route_key`・`LocalAction`・`Controls`、`view/tab.rs::{Signals,Viewer,write_overlay,paused_overlay_event,resume_paused_tab}` と `machine/ownership_tests.rs`、`view/tab/` の参照画面（新設）、`local_workspace.rs::{ProjectOwner,local_workspace_restore}`、`local_workspace/{render,editor}.rs::{frame_named,line,Editor,column_width,display_char}`、`local_work.rs::{ReadJob,verify_observation}`、`connection/tab.rs::{receive,read_selection_state}`、`connection/git.rs::verify_git_run`、`connection/local_workspace.rs::Endpoint::workspace_catalog` と有限HTTP exchange、`crates/tui/Cargo.toml` の既存path依存と `Cargo.lock` の当該依存行。根拠は research A1・A3–A5・A7–A10・A13、primary P2–P12・P14–P15・P18–P20
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

  - `Ctrl+B i` を通常の両起動の入力・専用queue・描画・固定表示のControlsへ結線する。種類・一覧・絞り込み・資料パス・本文・エラーの遷移を実装し、選んだ種類は取得中・一覧・本文・失敗の共通見出しに示す。候補の出所と各印、狭幅の確定抑止と可視選択を表示する。本文の原文を読み取り専用で所有し、制御文字と文字幅は描画で扱う。フォーカス交代時の同じreadの残り、UTF-8/paste、mouse/wheelを隔離する。
  - 元の実管理接続の前stamp、実state_read、通常参照HTTP、元run観測、同接続の後stampを、期限内の一つの取消可能なjobに結線する。共有DTOと有限エラー表、本文と資料のversion比較の違い、前後stampと画面owner/intent/kindの適用条件を確認する。期限は設計のmonotonic上限で一度決め、失効を画面イベントにする。キャンセルと復帰では先に旧job・専用入力・不要な本文を破棄し、元runの最新描画・ACKまたは明示再選択に進む。
  - 製品の適用処理で画面・intent・kind・PJ・接続・run・期限の不一致を個別に与える。前後stampのepoch/workspaceを同じに保ち、global source revisionだけが進む場合も単独に与えて採用を拒否する。旧画面の遅い応答を捨てることと、取消・再選択・期限切れ・読取り失敗の表示分岐を限定試験で観測する。

- [ ] T3: 同一の固定配布pairで通常利用を結合し、正式smokeと手順を揃える
      対象: 通常CLIと両実PTY入口を使う専用fixture（新設）、`scripts/smoke` と `.aidev/config.yml::smokeCommands`、`docs/{work-inspection,sodactl,tui}.md`、`crates/sodactl/src/main.rs::USAGE`、rootの `test-result.md`。再利用 `scripts/smoke_work_inspection.py`、`scripts/smoke_terminal_workspace_management.py::{setup,launch,one_outer_read,frame,normal,fence}`、`scripts/smoke_terminal_local_work{,_helpers}.py`、`runtime/work/tests.rs` の現在性試験。根拠は research A11–A12、primary P16–P17・P19–P20、design「タスクへの分解と検証」
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

  - 同じ私有PJ・通常sessionの実資料で、通常CLIの独立プロセス列と通常TUIの引数なし `soda`（私有HOME/XDGの既定state）および `soda --state-dir PRIVATE_DIR`（明示state）の両起動を一巡させる。通常CLIは既存の `workspace project get` で設定PJを確認してからlistする。二つのコマンドがそれぞれの時点を観測することを手順に記す。出所が異なる同名候補、部分結果、PJなし、相対資料、実ファイルの版交代、読取り前後のbytes/modeと実行印を観測する。CLIの応答相関・SIGINT検査を専用fixtureに通し、通常ファイル読取りの正例と組み合わせる。
  - 実TTYで絞り込み・長い日本語と複数ページ・狭幅resize・本文スクロールを観測し、保留応答に対するEsc/t/Ctrl+R、実PJの変更・解除・ABA、認証失効、元run/物理接続交代を確かめる。画面出力、実 `pane_ack`、内PTYで受信した入力を突き合わせ、連結キー・分割UTF-8/paste・mouse/wheelや古い結果の漏れと、復帰後の新しい入力を区別する。
  - 既存HTTP、PJ/files/Git、会話固定/メモ、質問・通常入力の関連回帰と正式smokeの実行入口を揃える。手順とヘルプに明示するID・種類・出所/版・主なキー・再選択・戻りを記し、私有fixtureの観測、負対照・復元、正式試験の記録を結び付ける。
