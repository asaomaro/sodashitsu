# 決定記録

## D1: 会話に固定した作業先でメモを残し再開する単位をfull/autonomousで扱う

- 背景: 前workで通常CLI/TUIのPJファイル操作がmainへ統合された。T9.04.workspaceは会話固定/メモの一般利用入口が残り、未受入のまま。ユーザーは全移行作業をaidevで停止せず進めること、利用単位の粗さ、工程別Sol/Terra、taskごとcommit/pushとmainへの自律統合を継続指示している。
- 決定: 同一Linuxサーバーの現在会話を明示PJへ固定し、固定先メモを保存/再開するまでを一workにまとめる。共有API/所有/保存とUIをまたぐためfull。変更済み現在の契約で扱い、移行/互換は作らない。
- 理由 / 代替案: bindだけ、CLIだけ、メモだけを別workに切ると利用者の経路と結合検証を分断する。SSH固定やWeb専用管理等は独立した受入範囲として残す。
- 影響: rootは一次資料と実行/state/Git、上流の内部点検はSol medium、実装/検証準備/独立点検はTerra medium。受入重みは固定したまま、今回で閉じない経路を完了扱いしない。

## D2: requirements内部点検の対応

- R1 should2: US2の受入へ交代保護AC2を追加し、機能要件にある利用不可理由の表示をAC1へ明記した。範囲や実装手段は変更しない。

## D3: 既存の権限と実体の証明を短命な確認IDへ束縛する

- 背景: root一次照合P5の受付前の会話/PJ交代は、既存処理中の強いguardやclient直前readだけでは閉じられない。CLIは別プロセスのprepare/confirmが必要で、TUIは管理WS/画面世代の交代も扱う。
- 決定: 同じ通常sessionのprivate opaque UUID contextに実BindingScope/Project/固定版と用途を捕捉し、現行のbinding/memory HTTPの受付と公開へ渡す。5分・全128・session16と既存IO4枠/5秒を守り、opportunistic pruneとdrainを使う。設定/解除は一回限り、memoはcurrent contextと独立したcontent CASで扱う。CLIはconnection_id:nullを明示しプロセス間で同sessionの確認IDを使い、TUIは実管理接続へも束縛する。旧形の無確認のpublic mutationを互換目的で残さない。
- 理由 / 代替案: client再readのみは転送遅延を保護できず、raw物理handle/会話IDの公開や独自crypto sealは不要な契約と実装を増やす。既存Broker・proof・Project・memo commitを使い、恒久的な新保存形式や無制限journal、常時pollを導入しない。cleanupはowner_currentでidle loginを延長しない。
- 影響: status/prepare/confirmとmemo current contextのstrict DTOを共有する。結果不明はknown scope/name/versionによる現在状態の観測であり、自分の成功を推定しない。Memo Ctrl+Sは既に表示した対象への明示保存を一回行い、毎回の余分なy承認を足さない。binding設定/解除と未保存破棄/結果採用には必要な確認を置く。各段階の資源・入力・遅い結果の寿命をdesign/architectureへ明記する。

## D4: design内部点検R1の境界を明確化

- 背景: 独立内部点検should2件。接続失効の整理順と、AC3が保持するファイル保護の合否が文書内で曖昧だった。
- 決定: lookup前のowner/connection整理は404、残る元/PJ証明の不一致は409。受付後は公開段階に基づく既存の拒否/unknown規則を適用する。既存memoryのno-link/owner/mode保護と応答を原文照合して明記した。
- 理由 / 代替案: 新たな権限処理や再試行を導入せず、現行primitiveを維持する最小の追記。
- 影響: source/TUI動作や受入範囲は変えず、server/client試験の期待を一意にする。

## D5: 原子的な置換まで同じ証明を保持し、Sourceは一回取得する

- 背景: root追読P23–P24で、既存binding/memoは保存直前callbackの検証と実renameの間に隙間があり、既存publish_reportを外側Source guardへnestするとSourceを再取得することを確認した。
- 決定: 既存persistのcommit_with_publicationを使い、Sourceのsnapshot/両workspace epoch、通常sessionまたは実接続、run/reportgateを短いruntimeprivate helperへ合成し、実renameまで保護する。Source/Authの再入、重いFS/registry/awaitをguard内に置かない。既存nonrefresh接続観測を最小範囲で製品化する。
- 理由 / 代替案: callbackの追加チェックだけではactual renameとの競合が残る。新しい保存APIや汎用権限フレームワークは既存primitiveの機能と重複する。
- 影響: T1の負対照はprepare後/受付前だけでなくearly authorization後/actual rename前も実観測する。既存current HTTPテストとHTTPfixture helperを更新し、旧無確認normal routeを維持しない。

## D6: architecture点検2巡で最小修正し実装へ進む

- 背景: R1 should3は旧先証明不要の解除、HTTP応答境界、確認IDのTUI保持。最小修正後R2 should1は図の結果不明分岐に設定/解除のメモ名がない点だった。
- 決定: 設定/解除は現在固定の観測、メモ保存は同じ固定の確認後に同名メモの観測と図を分けた。doccheck上限2巡を守りR3は行わない。
- 理由 / 代替案: 実動作や範囲を変えない説明の限定修正であり、上流文書をさらに往復させず後段の実結合検証へ渡す。
- 影響: T1/T2/T3の結果不明テストとcross/fresh finalでこの境界を明示して確認する。

## D7: 4タスクで検証し、負対照は検査の実効性を確認する

- 背景: tasks点検R1 should2を狭幅/復帰の実入力と3つの変異・assertで補い、R2指摘0。根本の受付前競合はジョブへ引き継ぐproofの出所にある。
- 決定: 子workを増やさず4タスクを直列で進める。T1〜3のみtaskcheck、T4はcross/fresh。N1は準備済みproof引継ぎを旧来の受付時再捕捉へ戻す変異とする。
- 理由 / 代替案: admissionの一検査だけ外しても旧proofを保持した後続guardが拒否し、負対照として無効になりうる。実際の保護を外した状態で狙ったassertが落ちることを記録する。
- 影響: root全実行/台帳/Git、Terra medium実装・試験準備。入力source/正例binaryを固定し、各検証済みtaskをcommit/pushする。

## D8: 共通の応答照合に既存sha2を使う

- 背景: protocolの通常メモ応答で本文/返却版と送出本文/保存版のSHA-256対応を検証する。workspace-filesはprotocolに依存するため、そのVersion型をprotocolから逆参照すると循環する。
- 決定: 既存採用済みのsha2 =0.11.1をprotocolのjson feature配下のoptional依存として使う。rootがcargo update --offline -p sodashitsu-protocolを実行し、lockfileはprotocol依存リストの1行追加だけで、外部package更新0を確認した。
- 理由 / 代替案: 手製hashや循環依存、CLI/TUIで別々の照合を作らず、既存ライブラリと有限本文の共有検証を使う。
- 影響: T1のCargo.toml/lockを同じsource freezeに含め、以後のrelease検証は--lockedで行う。

## D9: T1は同じタスクのまま新contextへ引き継ぐ

- 背景: 先行Terra mediumは共有DTO/registry/guard骨格を編集したが、context制約を具体的に報告してSTOPした。HTTP結線/metadata/fixture/競合試験は未完了。
- 決定: rootが全編集停止を確認してsource freezeと途中compileを行い、未完了T1を別のTerra medium contextへ引き継ぐ。4タスクの粒度は維持し、未検証の骨格を完了/受入/台帳増分としない。
- 理由 / 代替案: contextの継続だけで安全に完了できないため文書を増やしてタスクを細切れにせず、source差分と残件を同じtaskとして引き継ぐ。
- 影響: 同時に製品を編集するauthorは一人、rootの実行前にSTOP/freezeする規則を維持する。初回compile E0277は実行記録へ残して次の編集担当へ返した。

## D10: T1独立点検の期限表示を修正してまとめて検証する

- 背景: T1 R1はshould1。registryの実期限は5分だがprepare応答が常に300000msを表示していた。応答が遅いと残り時間を過大に示す。
- 決定: 発行した期限InstantをCompletionから応答へ引き継ぎ、応答生成時の残り時間を返す。root所有の未完了v3 compileを親argv/PID照合してSIGINTで取り消し、source freeze一致と子終了を確認してから修正し、新しいsourceで検証する。
- 理由 / 代替案: 既知の修正前sourceの重いLTOを最後まで走らせてから同じ変更を再buildする重複を避ける。TTL自体や要求権限は変更しない。
- 影響: v3 compileは285.616秒・signal INT(-2、wrapper254)で中断、PASS/FAIL/NCとして計上しない。v2既存正例37+protocol184はそのsourceの証拠として維持し、最終正例は修正後に確定する。

## D11: T2の既存プラグイン試験失敗を今回の受入と分離する

- 背景: 通常CLIの全package試験で既存plugin_managed3件がConfigurationUnsafeで失敗した。
- 決定: 今回のunit3/integration4と実サーバー経路の結果を記録し、既存失敗を合格にしない。代表1件は変更前の固定CLIでも同じprivate namespaceで2回同じ失敗を確認。切分け上限に従い追加追跡しない。
- 理由: binding/memory専用dispatch以外のplugin処理は不変更。隔離環境の祖先owner検査が疑わしいが、原因確定とはしない。T4最終受入・cross/fresh finalへ情報を渡す。

## D12: T3を同じ利用単位のまま実装口で分担し、rootで結合する

- 背景: T3の全コンテキスト読解を担当したTerraが容量の都合でEditor再利用口、その次がHTTP adapterまででSTOPした。未完をタスク完了とはしない。
- 決定: T3のwork/taskは分割せず、残る入力4ファイルと純粋な下書き/結果状態1ファイルをそれぞれ限定したTerraへ委譲。rootが通常Viewer/Signalsと画面を結合し、すべての実行を所有する。全作者STOP後だけfmt/source freeze/ビルドを開始した。
- 理由: 同じ機能を別workへ細分化せず、必要な実装口だけを狭く渡してコンテキストの反復読取りを減らす。
- 影響: compileで必要になった既存machine/ownership_tests.rsのSignals初期化追記はアンカー外の限定探索1件。T3 R1/R2と最終cross/fresh reviewに全結合差分を渡す。

## D13: 最終レビューの未保存確認を利用経路全体で直す

最終R1で記録の再照会経由の閉鎖/固定先変更/解除がdirty確認を迂回するmust1を検知しcoding/testを取り消した。Statusの離脱を保護し、修正中にrootが検知した退役dirtyのQuit退行も保護した。既定操作は現画面/owner/権限に応じてEdit/Retained/Invalidへ戻し、元対象を表示する。2新publicケース、実run lossの保留read経路、2独立guard変異のFAIL101と完全復元/同じpositive、修正後committed外部smokeと独立R2指摘0を根拠に受入。タスク粒度は4のまま、taskcheckの上限後に架空R3を追加しない。

## D14: 完了した操作と進捗段階の全体を区別する

親T8.02/T9と固定milestoneを監査し、設定済みPJの規約・スキル候補と本文/付属資料を通常CLI/TUIで読む操作を具体的な残りとして確認した。既存の通常PJ/files/Gitと本workの会話固定/メモは受入記録へ追加するが、T9.04.workspaceの1/12は未加算。67行/225段階/基準/重みを変更せず、残件は次の一つの利用単位で進める。一般ファイルのcreate/delete/renameやGit writeを新たな必須条件として発明しない。実アカウント・SSH固定/メモ・非Linux/専用Web/desktopは未受入。

進捗比較の初回に定義列noteの更新が基準変更として拒否されたため、noteを元の固定定義へ戻し、現況と具体的な残件はprogressNoteだけへ記録した。基準を上げて比較を通すことはしない。
