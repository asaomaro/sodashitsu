# 要件: 拡張から新しい作業ペインへのタスク依頼

## 背景 / 課題
native版の拡張は表示、公開操作、成果物配信まで利用できるが、制作指示ファイルを指定して担当エージェントを起動できない。既存の端末へ任意入力を許すと、利用者の作業や別の拡張・projectを変更してしまう。
出自は全機能native化の利用者指示と20261115-native-sodashitsu T7。前提は受入済み20261117-native-extension-artifacts。charterは存在しない。

## 目的 / ゴール
利用者が許可した実行中の拡張から、そのアプリ／追加ビューの明示projectを対象に新しい作業ペインへ制作を依頼できる。利用者と作者は、受付・起動指示・失敗・結果不明を区別して追跡でき、作業完了を誤認したり、同じ依頼で担当を重複起動したりせずに済む。

## ユーザーストーリー
- US1: 制作アプリの利用者として、指示ファイルから同じprojectの新しい担当を起動したい。なぜなら既存端末の入力を壊さず制作を任せられるから。（受入: AC1, AC2, AC3, AC4, AC-I1〜AC-I5）
- US2: 管理者として、未許可や終了した拡張が別projectで起動できないことを確認したい。なぜなら以前の画面や遅い処理が権限を再利用してほしくないから。（受入: AC1, AC2, AC3, AC5, AC7）
- US3: Rust／Node作者として、同じ現在契約で依頼と結果を扱いたい。なぜなら不明な起動を再送して二人の担当を作りたくないから。（受入: AC4, AC6, AC7, AC-I1, AC-I2）

## スコープ
### 対象
- サーバ側の起動。実runと現在のagent-start許可、main／view instance、明示projectを確認した種類一覧・タスク依頼・結果確認。
- project内の相対パスで指定した64KiB以下の通常指示ファイルと、そのprojectをcwdとする同じタブの新しい作業ペイン。対応を確認した種類のCLIに初期指示を渡す。
- 遅い準備／取消／失効／重複／保存とPTY生成を跨ぐ所有と有限な資源、失敗した作業ペインの確認、両言語SDK例と最小の実画面導線。
- 固定参照のtask機能は調査材料として使い、currentな値・権限・通常保存と復元へ直接結ぶ。
### 対象外（上位に残す）
- 別PCの操作元への要求、task.promptによる既存担当への追加入力、remote work/MCP、desktop-agentの画面操作は別workで実装する。このserver起動だけでT7全体を完了にしない。
- 任意実行ファイル／任意CLI引数の提供、既存端末への任意入力、agent会話・検出・利用状況・fork・graph・予約の全機能、LLMの処理完了保証。
- Node版の引継ぎ・旧形式reader・旧field alias・旧shell文字列の再現。OS sandboxや未測定の性能改善保証。

## 機能要件
- 実際に接続したproviderと現在許可に対応する機能だけを告知する。呼出側のowner文字列や一覧取得時の許可だけで起動しない。
- 作成と起動の対象を現在main／viewのworkspace/tab/pane/instance/projectへ固定する。別owner、未binding、明示project無しを拒否し、projectや許可が往復しても古い依頼を復活させない。
- 指示ファイルをproject内の通常ファイルとして確認する。絶対パス、traversal、symlinkや置換による逸脱、特殊fileや上限超過を安全に拒否する。fileの確認とCLIへ渡す指示の関係を明確にする。
- 新しい作業ペインだけを起動対象とし、種類ごとの初期指示形式と導入可否を確認する。導入・ログイン・依存の不足をLLMの作業開始／完了と混同しない。
- 失効後の新規受付を拒否し、準備後と起動commitの前に現在性を確認する。受付済みの処理の所有をcaller取消で失わず、既にcommitした処理を結果不明のまま再送しない。生成済みpaneを勝手に削除して利用者の操作を失わない。
- 同じ依頼の重複をまとめるか明示的に拒否し、別kindの競合や上限を区別する。結果確認だけで新しい作業を起動しない。
- 初期指示、資格情報、内部pathやコマンド全文を診断へ漏らさない。実操作の結果と不明を区別し、通常のPTY停止とserver shutdownに所有を接続する。

## 非機能要件 / 制約
full/autonomous aidev、root実装／一次source照合、重要な状態・権限・所有taskcheck、cross／fresh final／修正再review、各task local commit。途中push無し、全task完了時に履歴を維持する。元repoと固定参照、稼働server／PTY／実state／資格情報は不変更。検証は隔離state/HOME/portと試験専用agent実行体だけで行い、有料モデルや実アカウントのagentを勝手に起動しない。JS拡張は通常Node.js、backendはRust。上限とdeadlineをdesignで数値化し、数十fileになる場合はtasksで単層分割する。他OS／正式資源測定は上位へ残す。

## 完了条件
- [x] AC1: 実Rust／Node拡張の許可された現在main／viewから種類取得・依頼・状態確認ができ、無許可／偽run／別owner／別binding／project無しは実作用を起こさない。provider不在や未許可の機能を告知しない。
- [x] AC2: project内の通常指示ファイルだけを扱い、不正path、symlink、置換、特殊file、64KiB超過を拒否する。確認したfile／指示と実際の起動の関係を検証し、取消／失敗後のhandleを回収する。
- [x] AC3: 準備中の停止／登録変更／対象消失／project・許可の往復と遅い応答を入力に、旧対象の未承認起動や既存端末への入力をしない。受付済み作成／IO／PTYの所有はshutdownまで解決を追い、既知の生成済みpaneを確認できる。
- [x] AC4: 同じ依頼の重複、競合kind、lost reply、結果不明、lookup消失を検証し、再読出しで二重起動しない。受付・起動指示・失敗／不明とLLM完了を区別する。
- [x] AC5: 種類可否、CLI初期指示、project cwd、保存とPTY生成／通常restart、件数・byte・同時実行・時間の上限と過負荷を確認し、非破壊拒否と回収を検証する。指示や秘密を診断へ漏らさない。
- [x] AC6: current契約のRust／Node作者例を実provider／nativePTY／served Vueへ接続し、選択した指示で新しい作業ペインだけが生成される。未対応kindや別実行場所への暗黙切替をせず、利用者が起動先と結果を確認できる。
- [x] AC7: 重要負対照とexact復元、committed独立targetの恒久smoke、実browser／SDK／既存関連回帰、独立点検とfresh finalが通る。残operator／desktop／上位機能／他OS／正式性能を進捗へ引き継ぐ。

## 相互作用の受け入れ基準
- [x] AC-I1 開く／閉じる: 作者例で種類・指示ファイルと「新しい作業ペインで開始」を名前で識別でき、結果を読める。面を閉じても既に受付済みの処理が消えたと誤表示しない。
- [x] AC-I2 確定／取消: 起動前に対象と実行場所を確認でき、取り消した未確定入力では起動しない。受付後の取消／不明は再送や虚偽rollbackで扱わず既知結果を確認する。
- [x] AC-I3 キーボード: 種類・指示・実行／取消／結果確認をTabとEnter／Spaceで操作し、既存退出キーで本体へ戻れる。
- [x] AC-I4 フォーカス: 開閉と遅い結果で新しい利用者focusを奪わず、削除済みの面へ戻さない。作業ペインの作成で無関係な現在タブ／入力を切り替えない。
- [x] AC-I5 既存操作: 例のkey／wheel／pasteは既存PTYへ漏れず、通常のapp／追加view／displayと既存PTY操作を壊さない。

## 未確定事項 / researchで確認すること
固定参照のTASK_AGENT_KINDSにはclaude/codex/muse/agy/copilotがある一方、利用者文書の列挙は一部古い。種類ごとの実CLI初期指示の根拠と可否、指示fileの選択／読出し境界、現在Hubの保存・新pane／PTY起動commit、受付後取消と結果照会、Source ownership世代の共有、operator／desktopへの後続境界を一次sourceから確認する。現時点で利用者の製品方針判断が必要な事案はない。
