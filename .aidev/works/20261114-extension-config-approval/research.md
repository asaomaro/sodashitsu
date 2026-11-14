# 調査: 拡張設定と承認記録

## 調査の問い
設定schema/Unicodeと診断順、root/ファイル検査、fingerprint/lookup、保存形式/競合/取消を確認する。

## 判明した事実
- F1: 原典extensionConfig.ts Entry/File/parseExtensionsJson:48–160はstrict object。idはcommands.ts:13のascii64、command1024/description200/cwd1024のJS UTF16長。commandはtrim一致と禁止文字、cwdはabsolute。allow3値は重複拒否/並べ替え、enabled既定true/onUnresponsive既定pass、空description→null、projectのcwd指定を拒否。tabView/viewsはprotocol extension.ts:98–146。型/schemaの最初のissueを先に返し、重複id/allow/projectcwdはschema通過後のloop順。invalidな要素がある17要素arrayは先頭要素のエラーが先。
- F2: extension.ts FORBIDDEN_CHARS_RE/hasForbiddenChars:412–415はUnicode general categoryと特定不可視文字を拒否。Node v26.13.1/ICU78.3/Unicode17.0で全0..10FFFFを原典関数へ通し、746の拒否rangeを採取。Rustライブラリの別Unicode版で判定を変えない。孤立surrogateも禁止。JS trimの空白集合はこの禁則と違うため、trimの判定順を維持する。
- F3: capture-config.mjsはtracked protocol75modulesとserverのconfig/approval/store/atomicのみをtempへ型消去し、bare protocol importをtempの原典indexへ置換。server entrypointはimportしない。157parser、15digest、8key、9lookup、approval10/state9の合成fd readを実行。fixtures/extensions/config-approval.jsonに全sourcehash/runtime/変換方法/期待値を記録。初回のsource定数/型はrootが直読し、比較は今後のRust testsへ使う。
- F4: 原典loadUserExtensionsFile:175–207はO_NOFOLLOW|O_NONBLOCK、同じfdでregular/uid/mode022/65536byteとread上限+1/fatal UTF8を確認。TextDecoderは先頭UTF8 BOMを除く（直接parse JSONのBOMは拒否）。mode044はwarning。missingは空、symlinkは拒否。値をproblemへ入れない。
- F5: loadProjectExtensionsFile:237–365は.sodaのlstatでsymlink/非directory拒否→fileをnofollowでopen→同fdstat→root/.soda/fileの自uid/other-write拒否→祖先/までuid自分orroot、other-writeはstickyのみ許容→realpathが予定pathと同じ→bounded read。group-writeはroot/.soda/file/非sticky祖先のどこでもフラグを立てるが、それだけでは拒否しない。原典は場所の検査後からreadまでの同UID交換raceを脅威外と明記。
- F6: projectRoot.ts resolveProjectRoot:32–53はworkspace cwd（pane cwdではない）からfindGitRoot、canonical realpath、absolute/UTF16<=1024/禁止文字。explicitFolderならgit判定を飛ばす。ENOENT/ENOTDIRはnull、その他realpath失敗はerror。workspaceLabel.ts findGitRoot/gitDirFor/isBareRepo:55–115はgit commandを呼ばず.git directory/HEAD、gitdir file相対path、bare HEAD/objects/refs/config core.bareをたどる。default stat/readFileは全fs errorをnullへ落とす（rootの説明より広い）。gitConfigValue/simpleSection/stripComment:116–152もrootが直読。
- F7: approval.ts entryDigestは固定順v/root/id/command/description/enabled/allow(sorted)/onUnresponsive/cwdのJSON UTF8 SHA256。tabView/viewsは入らない（コメントの「全項目」より実装が狭い）。instanceKeyはuser:idまたはproject:SHA256(root):id。設定パスやコマンド参照先の内容はhash対象外。正規化済みrootが前提。既存の承認一致を保つため有効入力のこのfingerprintを維持する。
- F8: ApprovalStore.ts EntrySchema/RecordSchema/FileSchema:59–90、read:170–230は512KiB/256records/strict/version1。rootはabsolute/禁止文字なし、id/digest型、atは1–40unitsのみ（日付として解析しない）。approved.entryのcommand/descriptionは長さだけで禁止文字を再検査しない。root/id重複はcorrupt。数値version>1（JSON1e400のInfinityも含む）はfutureで読まず書かない。loadはcorrupt/unreadable/futureで空とproblem、missingだけ空でproblemなし。
- F9: ApprovalSet lookup:104–113はapproved.digest一致がdeniedより優先。noneはprevious approved.entryとdeniedBefore。decideApprovedはdeniedを消し、decideDeniedはapprovedを残し対象recordを末尾へ。revokeは全部、revokeApprovedOnlyはdeniedを残す。trim:399–405は新しい方のatでdescending stable localeCompare、256件。atが日付形式に限定されないため、任意文字列のICU照合順は今後明示的に扱う必要がある（未実装）。signatureはmtime/size/ino/ctime/mode/uidを含む。
- F10: ApprovalStore mutate/write/acquire:283–397は1instanceで単一write中busyを維持。wx0600 lock markはpid:random、lock取後readし直してreadable/futureを検査し、前のrecordを保持して変更。missing/corruptは再作成可。lock内容が自分のままかを読み直し、finallyも自分のmarkだけ削除。stale30sはmtime/ino/contentを2回比べてから削除。retry50ms/外側timeout2s。旧lock readFileは有限readではないので新実装ではbounded/no-followへ強化する。
- F11: 原典の「timeout後に書かない」はatomic開始前のcheckまで。writeFileAtomicはmkdir/mkdtemp/write/chmod/renameの各awaitへ取消を渡さない。capture-config.mjsのatomicTimeoutProbeで、import先だけをgateに替え原典ApprovalStoreのbodyを無改変で実行した。timeout internalが返った時点でfileなし→gate解除後にapprovedが保存された。fixtureにprobe結果とgate sourcehashを記録。probeはtempの自前stateだけを変更し原本/live不変更。既存test:227はread前のgateだけでこのfinal-write windowは未検証。
- F12: ExtensionStateStore.ts StateFile/read/load/setDisabledは128KiB/256keys/各1–160 UTF16units/strict/version1。missingは空、corrupt/unreadableはload ok:false。書くときunreadableは拒否、corrupt/missingは空から再作成可。順序付きsetで重複は消える。knownにないuser等のkeyを削除し、project:は保持。256超ならunknown project:を古い順で落とし、それでも超過ならinvalid_params。session lockで単一writerという前提。将来版はcorrupt扱い（approvalとは違うので黙って統一しない）。文字列はlone surrogateもschema上許容する。
- F13: persist/atomicFile.ts writeFileAtomic:9–26は親mkdir、同じ親へ.tmp-directory、write、chmod0600、rename、tmpのfinally削除。fsyncは無い。読み込み/backupの関数はこのworkの対象ではない。初回作成時はwrite→chmodまでのpermission窓があり、新実装はcreate時0600で強化できる。
- F14: primary docs https://docs.rs/sha2/0.11.1/sha2/ でSHA256/Digest API、https://docs.rs/getrandom/0.4.3/getrandom/ でfill APIをrootが確認。独自暗号/疑似乱数を作らずoptional依存として使う候補。実際の取得/build/ライセンス/manifestはdesign/codingで固定する。nix0.31.3/Tokio1.54.1は既存依存。

## 影響範囲 / 実現性 / リスク
extension-hostへ純粋config/approval/key/stateモデルを追加し、安全read/atomic/lockは全体architectureのpersist責務へ置く候補。serde_json Valueはlone surrogate/overflow/深いunknown項目で原典と違うため、protocol RawJsonの借用array visitor/UTF16表現と有限なschema歩行を使う。設定は64KiB上限、approval/stateは各512/128KiB。非正規文字を含む保存値も、動かす設定の妥当性と保存記録の妥当性を混同しない。

## 実装アンカー
- A1: 原典extensionConfig.ts Entry/File/parseExtensionsJson、protocol extension.ts ViewTitle/ExtensionTabViewSchema/ExtensionViewsSchema/hasForbiddenChars、commands.ts COMMAND_ID_RE、display.ts DISPLAY_NAME_RE。
- A2: 原典extensionConfig.ts loadUserExtensionsFile/loadProjectExtensionsFile、projectRoot.ts resolveProjectRoot、workspaceLabel.ts findGitRoot/gitConfigValue等。
- A3: 原典approval.ts、ApprovalStore.ts schema/ApprovalSet/read/mutate/write/acquire/trim、ExtensionStateStore.ts全体、persist/atomicFile.ts writeFileAtomic。
- A4: crates/protocol/src/raw_json.rs（array訪問/UTF16書出しの拡張候補）、crates/extension-host/src/config.rs/approval.rs/state.rs/store.rs（新規）、crates/persist（新規候補）。
- A5: fixtures/extensions/config-approval.json/capture-config.mjs、既存scripts/smoke/.aidev/config.yml/AGENTS/docs/migration/progress。

## 実装時の注意 / designへの申し送り
JSON構文は既存RawValueへ委ねる。Unicode版は採取rangeとruntimeを固定する。余計な未知値の本文をDebug/診断へ出さない。project root解決でgitを実行しない。approval/stateの破損とfuture扱いを区別する。fingerprintへviewを黙って追加して旧承認を無効化しない。

F11への対応では、確定前の取消（以後はcommit不可）と既にcommit権を獲得した確定中を区別する必要がある。FS syscallを開始した後の完全な取消/正確な2s終了は保証できない。commit中は完了を追える明示outcomeを返し「取消成功/何も保存されない」と表示しない案をdesignへ渡す。上位controllerは確定結果と最新recordを再読込してから実行する。原典より弱めず、強い主張はしない。bounded worker/busyを実完了まで保持し、timeoutで無限にworkerを追加しない。

atの任意文字列localeCompare互換は未解決。ICUを常駐で持たせるか、旧node実行時のsortKeyをoracleへ固定して全入力同等と誤認しない。通常のstore自身が生成するISO時刻だけならASCII順一致するが、外部で書いた有効文字列を勝手に無効としない。design前に追加調査する。

## 追加調査: 任意atの照合順
Node Intl.Collator既定はen-US/variant/default/numeric=false、ICU78.3/CLDR48.0。hostのlibicuは74.2で同じではない。ICU4X 2.4.0の一次docs/source comparison.rs/docs.rsをrootが確認（cargo infoで取得、workspace依存変更なし）。compare_utf16は孤立surrogateをU+FFFDへ置換するため、Nodeの孤立surrogate順とは異なる。原典への直接probeではD800<D801<DC00<FFFD。完全一致と主張して安易にICU4X/OS collationを入れない。正常なstoreが作るISO時刻ではUTF16辞書順が年代順で一致する。任意外部atのtrimはdataを勝手に落とさず明示拒否する案をD3として採る。

## fixtureのUTF16表現
Rust serde Valueでgolden全体を読むtest harnessがstateの孤立surrogate値で拒否されたため、oracle metadata/expectedに含まれるill-formed UTF16だけを{$utf16:[units]}で保存する。元のJSON source textはbackslash列のまま変更しない。semanticsは同じunitsで照合し、U+FFFDへの置換で期待値を変えない。capture artifactのstringNormalizationに明記。

## T2追加境界
基本157caseに加え、view id/default error/assistant/terminal/targets/shape順とemoji長の14edgeCases、および元parserのnode:path importだけをwin32 export shimへ替えた18pathCasesを採取する。共通source bodyは不変、shim hash/変換方法をfixtureに記録。PathFlavorの純粋検証で、Windows実filesystem検証の代用ではない。

## T2一次確認: Zod文字数はcode point
追加emoji oracleでdescription101個がacceptedになり、初稿F1の「JS UTF16長」が誤りと判明。rootが原典依存Zod4.6.5のv4/core/checks.js:265–312とutil.js:604 codePointLengthを直読。Zod string min/maxはUnicode code points（有効surrogate pairは1、孤立unitは1）。手書きparseExtRequestのlength/log slice/root discoveryのreal.lengthはUTF16のまま。この違いを実装/文書へ反映する。fixtureにZod2source hashと追加6境界、計20edgeCasesを採取。unplanned lookupはScope再利用の探索とZod内部確認の2件。

## T3追加oracle
原典private trimを型消去後のmoduleからexportするだけで呼び、257件のISO/legacy 2系列（expected retained ids、legacyはD3でRust拒否）を採取。原典ApprovalStoreのapprove/deny/revokeApproved/reapprove/revoke 5操作とStateStoreのprune/enable/corrupt・future再作成/上限7操作を自前tempだけで実行し、結果と次状態を保存する。関数bodyは無改変、trim sourcehashと変換方法をfixtureへ記録。
