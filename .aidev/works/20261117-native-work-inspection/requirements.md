# 要件: current PJの作業規約とスキルを確認する

## 背景 / 課題
上位20261115-native-sodashitsu T7の操作元agent/task.prompt/desktop routingとT8のremote workには、接続先の明示PJ・実体・規約・スキルを確認する共通の読取サービスが必要になる。先行する20261117-native-workspace-filesはc51a892で親受入済み。現Rust版にはこのwork inspectionサービスと画面がない（新規着手前のcrates探索、既存current file APIの範囲を確認）。charterは存在しない。

固定参照の機能調査ではwork/WorkContext.tsのscope/inspect/skillとwork/skills.ts、docs/remote-work.mdが対応する。旧Nodeのwire・保存・無制限な例外処理を再現する条件ではなく、新規利用向けの必要な機能を確認する材料として使う。

## 目的 / ゴール
利用者と後続のエージェント連携サービスが、現在の認証と明示PJの実体に結び付いた作業規約・スキルを確認できる状態。別PJや古い一覧から誤った本文を読まず、資料の読取がコード実行や任意のホストファイル公開へ変わらない状態。

## ユーザーストーリー
- US1: 利用者として、現在のPJに対する規約と使用可能なスキルの出所・説明・本文を画面から確認したい。なぜなら、作業を依頼する前に接続先の指示と利用できる内容を判断できるから。（AC1, AC2, AC3, AC6, AC-I1〜I5）
- US2: エージェント連携サービスの開発者として、実際に確認したPJ/スキルだけを読めるサービスを使いたい。なぜなら、操作元や別マシンへ後で接続しても作業先の取り違えや読取権限の拡大を防げるから。（AC1, AC2, AC3, AC4, AC5, AC7）
- US3: 管理者として、多数・壊れた・遅いスキルや切れた接続がサーバの端末と終了を妨げないようにしたい。なぜなら、実行基盤の資源使用を有限に保ちたいから。（AC2, AC4, AC5, AC7）

## スコープ
### 対象
- 認証されたcurrent workspaceの明示PJと実体の確認、および対応するエージェント種別に応じたPJ規約の読取。
- 固定された対応ソースからのスキル一覧・メタデータ・出所の提示、確認したスキルのSKILL.mdと配下の許可されたテキスト資料の読取。
- 対応する規約ファイル、探索root/境界、重複・優先・symlinkの扱い、metadata grammar、上限・失敗/部分結果をresearch/designで明示する。callerが任意のホスト探索rootを指定する機能にはしない。
- current APIと最小Vue導線。現在workspaceから開き、エージェント種別を選び、一覧から規約/スキルを読み、必要な相対資料を明示的に選んで戻れる。
- 作用しない読取の有限性、PJ/認証/実体/metadata変更・取消/終了所有、実FS/current API/served DOMと恒久smoke。

### 対象外（上位へ残す）
- agentの起動・追加入力・machine/SSH/操作委譲・desktop routing、一般MCP/exec、スキルやスクリプトの実行/導入/編集。
- 作業先bindingの永続化、メモの作成/更新、Claude/Codexのネイティブ会話データ/履歴転送。必要なagent identity/machine/providerが利用可能になってから別workで結線する。
- Git、汎用ファイル作成/rename/delete、バイナリ/画像viewer、全TUI/CLI/desktop/残Vue、他OS正式受入/正式性能/配布更新。
- 旧Node設定・認証・wire・初回状態の引継ぎ/互換API/自動変換。本workだけでT7/T8や全Rust化の完了とは扱わない。

## 機能要件
- current認証/呼出元の明示workspace/PJだけを対象にし、cwdや別workspaceを推測して代用しない。未設定/失効/PJ変更・解除・往復/実体置換後の古い読取結果を採用しない。
- 一覧にはスキルの名前・説明・種別/出所と、どの確認結果に結び付くものかを示す。重複、読取不可、不正metadata、上限による省略を完全成功と混同しない。
- metadataの収集や資料の表示で、コード・plugin・scriptを実行/importしない。本文は表示用のデータとして扱い、別サービスの実行権限を付与しない。
- 確認した対象からSKILL.mdや相対資料を読み、対応ソース外へのpath逸脱・リンク経由の逸脱・特殊file・過大/非UTF-8資料を安全に拒否する。対応ソース自身の明示的な実体と配下の境界を区別し、symlinkの扱いを文書化する。
- 一覧後のsource/PJ/実体/metadata変更を検査する。古い選択が別のスキルへ勝手に置き換わったり、新しいrootへ自動fallbackしたりしない。
- 探索件数/深さ/metadata/text/応答/保持数/時間/同時実行を有限にする。observer取消後もaccepted IO/handle/namespace leaseを実settlementまで所有し、停止へ接続する。idle pollingや無条件の自動再試行をしない。
- UIは現在のPJ/種別/出所を明示し、部分結果・失敗・対象変更を区別する。開閉/種別変更/明示更新/資料選択で古い表示を現行と誤認せず、遅い結果で現在のfocusを奪わない。

## 非機能要件 / 制約
利用者の全task継続指示によるfull/autonomous aidev。rootが実装と一次source/仕様を確認し、重要な状態・権限・所有・protocol taskcheck、cross/fresh final/修正再reviewを行う。task local commit、途中push/PR無し、履歴維持。新規利用向けRust backend/維持するVue、JS拡張Node/Python音声の方針を変えない。

元repo・固定参照は不変更でread-only調査だけ、稼働server/PTY/実state/実資格情報を不変更。検証はprivate HOME/PATH/cwd/state/PJ/portと専用スキルfixtureを使い、実HOMEのスキルや認証ファイルを走査してテストしない。ログへtoken・本文・自由なOS例外を出さない。数十fileになる場合はtasksで単層分割し、既存の有限FS/認証/Source/IOを調べて再利用する。

## 完了条件（受け入れ基準）
- [x] AC1: 実認証/current workspace/明示PJ/実体に結び付いた規約・一覧・本文読取を実APIで確認し、別caller/未設定/失効・PJ変更/往復/実体置換の古い要求を拒否する。
- [x] AC2: 専用実FSで対応root・重複/優先・不正metadata・symlink/逸脱/特殊file/非UTF-8/過大資料を入力し、安全な結果/拒否と出所・部分結果を確認する。
- [x] AC3: 種別に応じた規約・スキルmetadata・SKILL.mdと許可相対資料を読め、catalogue後のsource変更を検出する。収集/表示がscriptやpluginを実行しない。
- [x] AC4: 件数/深さ/byte/deadline/同時IO/保持の上限を検証し、遅い読取・取消・接続断・停止で既存PTYや実IO所有を壊さない。
- [x] AC5: request/応答の厳密なcurrent契約と有限の固定error、秘密非露出、失効時の閉鎖/後片付けを確認し、旧format reader/兼用台帳/架空の権限を作らない。
- [x] AC6: 実server/current API/served Vueから、PJ/種別→一覧/規約→スキル本文→許可資料→戻るが操作でき、失敗/部分結果/更新とlate結果を正しく示す。
- [x] AC7: 重要負対照/実build/named failure/exact復元、関連回帰、committed独立target恒久smoke、重要taskcheck/cross/fresh finalが通り、残機能・他OS/正式性能を引き継ぐ。

## 相互作用の受け入れ基準
- [x] AC-I1 開く/閉じる: workspaceの規約/スキル操作から開き、閉じる/Escapeで閉じる。PJ未設定は既存設定への案内を示し、勝手に別PJを使わない。
- [x] AC-I2 選択/取消: 種別/一覧更新/スキル/相対資料は明示操作。読取失敗や対象変更では更新と再選択を案内し、本文の混在や自動実行・自動再送をしない。
- [x] AC-I3 キーボード: Tab/Enterで開く→種別→一覧→本文/資料→戻る/閉じるが完結する。本文の選択/コピー、通常の検索入力とIMEを妨げない。
- [x] AC-I4 フォーカス: 開くとツールへ、閉じると現在の可視起点へ戻す。待機/古い結果/種別・PJ切替で現在の入力からfocusを奪わず、削除済み起点へ戻さない。
- [x] AC-I5 既存操作: modal上のキー/ホイール/貼付がPTYへ漏れず、開閉/更新/結果表示で端末入力・既存拡張操作を再送しない。

## 未確定事項 / researchで解消すること
対応するAgent Skills metadata/種別固有の規約・探索root/優先/symlinkの公式仕様、既存Rust file provider/Source/CallerGrant/operation leaseの再利用境界、有限catalogueと本文読取の間で固定する情報を一次source/専用probeで確認する。ユーザーの製品方針判断が必要な事案は現時点でない。
