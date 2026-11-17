# 決定記録

## D8: 失効rowをaccepted IOの参照が消えるまで課金する
- cache entryはcurrent flagとArc<Record>を持つ。失効/TTL/置換でcurrent=falseとしてlookup/最終採用を拒否するが、queued/activeがArcを持つ間はentryとcount/byte課金を残す。table以外の強参照が無いrowだけを回収し、最後のlarge dropはguard外で行う。RowのWeakや外部へのArc公開は作らない。
- これにより退避済rowのpayloadをqueueが隠して保持する抜けを避ける。512KiB/16/owner4はcurrent・参照中inactiveを含む。active1/queue4、workerの一時Core結果とguard外退避dropも有限で、heap実測値とlogical byte課金を混同しない。

## D7: runtimeのactual境界とreadonly cacheの詳細
- FileBrokerへの内部bridgeはactual caller ownerも保持し、同runtime/session/current PJ epochを検査する。owner失効によるcache cleanupはAuthServiceへ非更新の内部owner照合を追加し、last_seenを延長しない。これはcleanup専用で、IOの認可は必ずactual CallerGrantで行う。
- startupでHOME/CODEX_HOME/CLAUDE_CONFIG_DIRと固定admin rootを一度だけcaptureする。private start helperへtrusted rootsを渡せるようにし、実HTTP試験はprivate fixtureで行う。HTTPからhost rootは指定できない。
- readonly catalogueはTTL最大15分の有限cacheとする。同owner/workspace/kindの明示inspectは前のcacheを置換し、quota/保持byte確保時は同ownerの古いcacheだけを退避候補とする。他ownerを退避しない。入らなければ既存を壊さずbusy。退避IDはnot_found、accepted jobはArcを実settlementまで持ち、最後にrecordが現行か確認する。refreshやworkspace閲覧で15分待ちを強いないためのlocal implementation choice。expires_atは失効/退避までの最大期限。
- Core metadataは128KiB以下。runtime rowのowner/binding/clock/Arc等もglobal512KiBへ課金する（row上限はCore128KiB+binding path4096+固定128byte）。全体16/同owner4、active1/queue4は維持する。RootCoreのbudgetを再設計せず小さいbinding overheadを明示する。

## D6: cross上限後の規約probe容量修正を最終reviewで確認する
- cross R1は空/不存在規約の保持漏れ、R2はその修正でprobe容量不足をhard Limitにしてpartial契約から外した点をshouldとして報告。両方を修正前にCLIへ記録した。crossは上限2巡なのでreset/別名による追加crossは行わない。
- source採用前に固定規約候補の最大保持量を予約し、採用済sourceのguardを落とさずpartialへ収める。処理後に未使用予約を返し、最終logical bytesは実際の保持課金へ戻す。actual guard負対照/全Core検証/外部committed smokeを行い、新しいfresh finalに全Coreとこの修正の確認を依頼する。

## D5: Core実装時の狭い補足
- workspace-filesの既存readは512KiB固定だったため、同じdescriptor/stable/parent検査を保って上限だけ下げるread_boundedを追加。既存readは512KiBで呼ぶ。metadata用128KiBをstat段階から適用し、write文書登録はしない。無関係なFS frameworkや旧format readerは追加しない。
- catalogueはrootだけでなくsource/skillの親chain identityと固定rule priorityの存在/版を保持する。nearest Git markerの存在/identityも固定し、途中で近い.gitが出現して祖先の参照範囲が変わればchangedとする。これらのpath/metadataもlogical byte予算へ課金し、global itemでもPJを最初と最後に再検査する。
- explicitly invalid CODEX_HOME/CLAUDE_CONFIG_DIRは固定診断で不採用にし、missingの通常defaultと区別する。別rootへ無断fallbackしない。YAMLはlibrary仕様どおり標準string tagをinertに扱い、独自tag/includeは拒否する。

## D4: 単層3子と親統合の計画
- 決定: architectureのCore/runtime/UI境界を3子として直列に進める。各子の詳細tasksは当該工程で作る。親T4はcodingでなく統合test/review/deliverで消化する。
- 理由: 全体数十fileを一度にレビューせず、利用者価値を共同検証する高結合機能として段階点検する。独立refactor workへの分離や多段splitは行わない。
- コミット: 利用者の各task local commit/無確認自律の明示指示を優先し、Conventional Commit形式でscopeを選んでコミットする。本作業が新規作成する成果物も指定scopeでstageする。無関係なuntracked vendor targetは含めない。途中push/PR無し。

## D3: 固定sourceとreadonly catalogueを小さく実装する
- 決定: PJ/最寄りGit境界内の祖先、起動時に固定するuser/engine home、Codex adminの所定名だけを参照する。一般CLI設定やplugin-cacheの自動再帰探索は含めない。名前の衝突は出所付き併存とし、実体の同一候補だけdedupeする。
- symlink: 明示設定したPJ/HOME/CODEX_HOME/CLAUDE_CONFIG_DIR自身は既存pinned root方式で許容するが、その下のsource/skill/資料のsymlinkは拒否し、一覧で省略を知らせる。リンク解決用の別host-root権限は追加しない。実CLIの全探索互換ではなく、対応sourceのinspectionである。
- 代替: 任意path・CLI設定全読込・plugin cache再帰・全alias解決は、不要なhostファイルの露出と保持/再検査範囲を増すため採らない。公開files.readの流用も書込文書quotaを使うため採らない。
- 実装: Coreのproject/read/listと固定ファイル読取を使う。actual PJ bindingだけを既存FileBrokerから狭い内部APIで取得/検査し、新しい有限readonly ownerで処理する。file書込の状態機械へ新種jobを混ぜる案は、catalogueの保持/取消とwrite ownershipを結合するため採らない。
- parser: 隔離検証済みserde-saphyr 2.1.1 deserializeのみ、no_schema/固定budget/duplicate・tag拒否。通常のClaude optional name/descriptionは明示default、不正YAMLの修復は行わない。
- 承認: humanGates無しのautonomous。方針とdesignは同じapproveゲートで受ける。数十fileになるためarchitectureとtasksで単層分割する。

## D1: 全体継続の次に固定PJの規約/スキルinspectionを進める
- 背景: 利用者は全Rust化をaidev/autonomous/task local commit/途中push無しで継続するよう指示済み。共通PJファイルfamilyはc51a892で親受入し、T7 operator/task.prompt/desktopとT8 remote workには作業先の規約/skills確認が残る。
- 決定: full/autonomousでcurrent認証・明示PJのreadonly work inspectionと最小Vueを次の依存producerにする。固定参照のWorkContext/skills/remote-work文書は機能調査だけに使い、rootが公式仕様/実装を確認する。数十fileならtasksで単層splitする。
- 理由 / 代替案: 現時点で本物のmachine/helper/agent session providerがないため、それらを仮実装してoperator能力を告知しない。binding/memory/会話転送/実行は後続へ残し、まず安全に規約/skillsを確認できる状態を作る。T7/T8全体の完了扱いにはしない。
- 影響: 既存feature branchと履歴を維持し、途中push/PR/確認待ちを挟まない。researchで公式の探索/metadataと安全なFS/現在権限の接点を確認してからdesignへ進む。実HOMEの走査や実モデルをテストに使わない。

## D2: 候補の読取とCLI実行時の有効化を区別する
- 背景: 公式現行資料ではClaude/Codexで探索/同名/optional metadata/規約設定が異なる。全設定やpluginの実行時展開を再現しないと、見つかったSKILL.mdをCLIで有効と断定できない。
- 決定: 本workはnative対応sourcesからの規約/skill候補のreadonly inspectionとし、出所と本文を提示する。実CLIの起動可能/有効な権限は告知しない。US1の使用可能とはこの読取対象を指し、実行可能の保証にしない。
- 理由 / 代替案: プロセス起動/設定の推測やsecretを含みうる一般設定の読取をmetadata閲覧へ混ぜない。現行CLIの通常optional/defaultを扱うことと、旧Node wire/無効YAMLの修復互換は別として設計する。
- 影響: researchの公式根拠/隔離YAML probeをdesignへ渡す。product依存/コードはまだ変更していない。明示PJ/actual認証と資源上限の要件は不変更。

## D9: runtime shutdownの故障判定は実settlementと故障元を区別する

T3必須結線後の全server libで、既存CAS保存失敗2件がPersistenceではなくShutdownIncompleteとなる退行を検出。work ownerの全Clients::Fault→Internal変換を廃し、自身のworkerがInternalを返したときだけactual joinの結果に保持する。外部faultで受けたstopはactual IOをjoinしてOkを返し、transportが他サービスと従来のFault/Persistenceを判断する。自身のworker/owner故障はInternal、actual namespace lease/cleanup ownerは保持。新規利用の通常終了動作であり互換fallbackではない。

## D10: familyはlocal deliverで着地し全移行へ継続する

利用者のtask local commit・最後に履歴維持push・確認不要なら停止しない指示を正典とする。tracker:none/remote無し、途中push/PR無し、人間reviewは未実施で最終時へ集約。全12AC/子+親cross/fresh final/committed独立target恒久smokeを受入し、本familyを作業branchへlocal commitする。共通PJ規約・スキル候補のreadonly producerだけを上位T8へ反映し、T7 operator/task.prompt/desktop routingと上位残機能/otherOS/正式性能は未完了のまま次workへ進む。原Node repo/固定参照/稼働stateを変更しない。
