# 調査: 通常CLI・TUIの規約・スキル参照

## 調査の問い

- Q1: サーバーの現行参照契約・探索と出力の共有型は何か。クライアントで再発明する必要があるか。
- Q2: PJ/資格/期限と実ファイル、取消したIOは誰が所有し、古い結果の採用はどこで防ぐか。
- Q3: CLIと両通常TUIに入口を足す実装アンカーと、表示/原文・入力/復帰の既存部品は何か。
- Q4: 読取り専用の一覧/本文/資料指定に適する操作規範と、この製品の既存操作との違いは何か。
- Q5: 実プロセス/TTY/CLIの検証を私有環境だけで実施できるか。

## 判明した事実

rootが固定TS/現行Rustを直読した詳細索引は [primary-notes.md](primary-notes.md)。変更前baseは `5ccaff04`、TS参照は `176b20258b2082fa92b70abebc07e08e3023caef`。以下のAは実装アンカーも兼ねる。

- A1 / Q1: `crates/work-inspection/src/{contract,codec}.rs` はInspect/Readの要求・返信、Kind/Role/Source/diagnosticsを公開し、厳密なJSON・必須null・相関の材料・原文SHA・上限を既に持つ。ReadRequestのpathは本体ならnull、スキル配下の資料なら相対FilePathで、`SKILL.md`を資料として再指定しない。APIはPOST `/api/v1/work/inspect` と `/api/v1/work/read`。CLI/TUIのクライアントはこの既存DTOを利用できる（primary P2–P4）。
- A2 / Q1: `work-inspection/src/{sources,catalogue,read}.rs` の探索と原文/実体の再検査が通常機能を担う。候補は実行許可ではない。旧TSの探索/正規表現YAML/切り詰めを再現せず、Nodeや新しいFS/YAML処理をクライアントへ追加する必要はない（P1, P8）。
- A3 / Q2: `server/src/runtime/work/{mod,owner,records}.rs` はactual caller、PJ専用epoch、catalogue owner/current/期限、queue4・IO1・観測5秒と実IO終結を所有する。取消後も実処理の枠/leaseを失わず、返信直前にも現在性を検査する。readはcatalogueを延命しない（P5–P7, P19）。
- A4 / Q2: `files/inspection.rs::InspectionBinding` / `files/scope.rs::with_binding` と `panes/source.rs::workspace_version` はPJ専用epochでABAを検出し、無関係なfocus/layoutではcatalogueを失効させない。一方、`panes/source.rs::current_with_revision/next_revision/with_version` のglobal revisionはすべてのdomain publicationで単調に増える。両者を混同してはいけない（P7）。
- A5 / Q2: `web/src/work-client.ts::WorkClient` はworkspace/project/connection epoch/generation/revision/kind/intentを照合して、取消した読取り・古い本文を採用しない。workCatalogueとReadReplyの各ID/path、原文SHAと本体の元版も照合する。PJ publicationをVueのcoalesce前に観測する。既存の参照画面はこの所有を使い、FSを継続監視する画面ではない（P9–P10）。
- A6 / Q3: CLIの起点は `crates/sodactl/src/workspace.rs::run` と `workspace/{files,work}.rs`、`machines.rs::Server::{connect,request}`、`client.rs::{http,server,option_pairs,response_bytes}`。通常Cookie、verified TLS/CA、no redirect/retry/proxy、10秒と有界bodyを使える。通常参照の入口はまだなく、`work skill`は担当ペインの別契約（P13）。
- A7 / Q3: TUIの起点は `view/tab.rs::{Signals,Viewer,write_overlay,paused_overlay_event}`、`input.rs::Action/Overlay/route_key`、`interactive.rs::LocalAction`、`input/extended.rs`、`view.rs::Controls`。小文字iのprefix割当は未使用。新しい参照モードではinput queue/隔離/固定表示の無効化も揃える必要がある。read-onlyなのでmutable workの下書き・送出記録を複製する必要はない（P14）。
- A8 / Q2–Q3: `connection/tab.rs::receive` は各state_changedのPJ変更をproject_generationへ反映する。`view/tab/local_workspace.rs::ProjectOwner`、`connection/tab.rs::read_selection_state`、`connection/git.rs::verify_git_run`、`local_work.rs::ReadJob/verify_observation` が、画面・元の実run・遅い読取りを扱う参考。cached pane/runだけを実際のrunの証明にはできない（P11, P14）。
- A9 / Q2: TUIは既存 `connection/local_workspace.rs::Endpoint::workspace_catalog` から、実management connectionを検査した `apps::ProjectCatalog` のepoch/workspace/global source_revisionを取得できる。`apps/catalog.rs::Broker::catalog` は同じSource revision/Documentをguardし、API値はIOの権限ではない。遅い返信を採用する前後の追加照合の材料は既存APIにある。これはPJ専用stampではなく、操作中の無関係なdomain変更にも保守的に反応し得る（P12）。
- A10 / Q3: `local_workspace/{render,editor}.rs::{frame_named,line,display_char,column_width}` は名前/本文の端末制御文字・Bidiを安全に表示し、raw CRLF/TAB/UTF-8を原文から分ける。リスト/縦横scrollや読取専用本文に使える。`local_workspace_restore` は同runの新描画/ACKと通常入力への復帰を担う（P14–P15）。
- A11 / Q5: `scripts/smoke_work_inspection.py` は実通常session・実WSでPJを設定し、私有ルートの規約/スキル/資料・原文/変更拒否・再起動後の旧ID拒否と新取得を実行する。固定 `/etc/codex/skills` が実在すれば停止し、実system資料を走査しない（P16）。この入口を現在の配布sodaで実行しPASS、前後source1885件のbytes/modeは同じだった。新CLI/TUIの受入はこれから行う。[基線](test-result.md) [receipt](evidence/baseline-http-inspection-v1.json)
- A12 / Q5: `smoke_terminal_workspace_management.py::{setup,launch,one_outer_read,frame,normal,fence}` と既存local work fixtureは実外/内PTY、両通常起動、返信保留・実描画/ACK/受信の証拠を持つ。新しい参照は会話の報告を前提としないため、binding用helperのreport-hook注入をそのまま要求しない（P17）。
- A13 / Q1–Q3: `crates/{sodactl,tui}/Cargo.toml` にwork-inspection依存はないが、root workspaceに既存path crateがある。公開DTOを参照する依存追加で済み、新しい外部依存/registry解決/探索基盤を導入する必要はない（P18）。

## UIの規範と既存操作との比較

外部一次資料はrootが2026-12-04に開き直して確認した。APGはWeb用の規範であり、TUIへDOM/ARIA属性を持ち込むのではなく、focus・選択・取消・復帰の判断材料とする。

| 参照 | 開く/確定 | 取消/閉じる | キーボード/フォーカス | この機能への材料 |
| --- | --- | --- | --- | --- |
| [APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) | 開いたら内部へfocusを移す | Escapeで閉じる | Tab/ShiftTabを内部へ閉じ、閉鎖後は元の起点、消失時は論理的な代替先へ戻す | 背後のPTYを操作不可とし、旧起点を確認できないときに別runへ自動で入力を流さない |
| [APG listbox](https://www.w3.org/WAI/ARIA/apg/patterns/listbox/) | 選択とfocusは別。上下でfocus、Home/Endやtype-aheadを用いる | モデルによりfocusだけでは選択を変えない | 単一選択でもfocus追従は任意 | 行移動と本文のネットワーク読取りを分け、Enterを明示した参照にする材料 |
| [less(1)](https://man7.org/linux/man-pages/man1/less.1.html) | 端末上の本文閲覧 | qでpager終了 | 行/ページ移動、/検索を持つ | 本文の縦横scrollと明示した検索/フィルターの参考。外部pagerやlessのeditor/実行機能は導入しない |
| 現行Vue `WorkInspection.vue` / `work-client.ts` と通常TUI local_workspace | 種類/候補/資料を明示、取得済み一覧を絞り込む | Esc/戻り/閉鎖で旧readを取消 | Vueはdialog focusとevent隔離、TUIはprefix→overlay→元runの描画/ACK | 既存製品の入口/階層・入力隔離・復帰を優先する |

違いの扱い: lessの単独qと本製品のprefix qは同じ意味ではない。階層を持つ参照画面では既存TUIのEscで戻る操作とprefixによる終了を優先し、文字入力のqを全画面終了にしない。一覧のfocus移動だけで本文を勝手に読む必要はない。名前・出所・相対pathと選択を見分け、ページ移動/絞り込みでも選択行が表示外にならない設計へ引き継ぐ。

## 影響範囲

通常CLIのworkspace family、通常TUIのoverlay/input/読み取り・復帰と両crateのpath依存、検証fixture/専用smoke/手順/ヘルプ。共有型とサーバーの現行IO/探索/保存方式を再実装する必要はない。既存Vue/担当ペイン/JS拡張/音声Pythonを変更する必要もない。

## 実現性 / リスク

- 既存APIと公開DTOで種類・候補・本文・相対資料を一巡でき、実配布のHTTP基線も通る。
- 返信がネットワークで保留される間のPJ/接続/画面交代は、サーバーのIO前後の検査とクライアント採用を別に扱う。TUIはgeneration/kind/ownerと既存のcurrent run/Source観測を用いる余地がある。global source_revisionを使う場合は、無関係なdomain変更も保守的な取消原因になる範囲と案内をdesignで決める。
- FSの変更は既存の読取検査と明示した版のsnapshotとして扱う。サーバーの返答後も全資料が最新であり続けることや、FS全体の原子的snapshot・常時監視は保証しない。
- coreのキャッシュ上限/実IO所有と、クライアントの一画面/一本文/一readの所有を混同しない。read-onlyのために保存actorや無制限な背景job/本文historyを追加しない。
- fixed realmのsystem roots・実資料を試験から走査しない。既存fixtureの不在検査を保ち、新しい出所ケースは私有root/namespaceで作る。実ユーザーへの設定/フック導入は不要。

## 実装時の注意

- 本体readの版は選んだ候補の版と一致する必要がある。付属資料は独立した版なので、本体版との比較ではなくcatalogue/item/pathと本文SHAを検証する（A1, A5）。
- missing pathはwire上で明示nullとし、省略やSKILL.md資料指定を互換的に救済しない。エラーは有限status/codeだけを診断へ出す。
- 既存renderが安全化する前の原文をCLIへ返す。文字幅/表示置換を保存やSHA検査へ混ぜない。
- 新しいキーはplainとCSI-u、overlay中、固定表示のControlsまで点検する。same-read末尾・分割paste/UTF-8・mouseの隔離を省かない。
- source/配布pairを固定し、author STOP後にrootが実行する。release targetを再利用し、意味のある変異の前にpositiveを保存する。source bytes/modeの復元と同じ保存positiveの再通過、committed外部正式smokeを分けて記録する。

## designへの申し送り

実装は通常CLI、通常TUI、結合検証/手順の3程度のタスクにまとめる。コマンド名と未使用prefix、一覧/本文/相対資料入力の状態と戻り、原文/部分結果/相関、所有/期限/遅い結果の採用と取消、既存部品を使う現在性の照合点をdesignで具体化する。API/探索の再発明を避け、global Source観測を用いる場合の保守的な取消を明示する。必要な事実は揃っており、ユーザーの方針確認が必要な未確定は残っていない。具体的なクライアントの状態設計は次工程で決める。
