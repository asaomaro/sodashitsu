# 設計: native host直接接続

## 方針 / 根拠
research A1–A9とGit一次資料/実probeをroot確認済み。新coreへStore/Controller/launchを一括直接切替し旧公開型/featureを解除する。core追加は既に別leaf、未使用旧file/oracle/toolの物理削除は次cleanupへ分ける（D1）。同時にold/newを読むfallbackや型/feature aliasは作らない。保存/プロセス所有を跨ぐためarchitectureを実施する。

## 設定 / native IO型
store::configにConfigLoad{entries:Vec<registration::Entry>,problem:Option<String>,warning:Option<String>}を定義。既存same-fd/private/mode/ancestor/symlink/canonical検査後、registration::Document::parse(bytes,Scope)へ直接渡す。BOM/旧shape/未知版は固定problemで全entryを不採用。missingのみ空。Entryはscopeとreadonly getterを持つ恒久的native型のまま、旧ValidatedEntryへ変換しない。

store::approvalはApprovalLoad{document:trust::Document,problem:Option<String>}。missingは空/問題なし、不正/未知版/読込不能は空の権限＋固定problem。SnapshotはLoaded(native Document)/Missing/Corrupt/Unreadable、旧Futureや任意日時は不要。writeはmissingだけ空初期化し、CorruptはApprovalInvalid、UnreadableはApprovalUnreadableで非上書き。

Mutationはnative Entry/Digest/u64 at_ms（approve/deny）またはroot/id（revoke2種）。入力検証はnative trustのpure Change計画を使い、旧probe Recordや日時placeholderを作らない。WriterGate/host共通Pool/finite timeoutを維持し、lease取得→最新disk再read→pure plan→全体有界encode→lease verify→PreparedWrite/commit(Some lease)→lease release。失敗/取消/commit不明/cleanup/settlementを従来の正常IO結果のまま伝える。新record超過や出力超過はTooLarge、その他の不正入力はInvalidInput。不変ならchanged:falseで保存を省略し、不正既存記録をno-opで修復しない。

## controller / 権限 / 所有
Desiredはnative Entry/Digest、ApprovalLoad.documentでlookup。hash/instance keyはtrustへ直接呼ぶ。scope/root不整合やhash構築失敗は当該entryをproblemとして不採用、panicや実行許可へ変換しない。root一覧は既存BTreeの標準String順を使い、UTF16 sortを削除。NativeAllow/Unresponsiveへ全consumerを変更（on_unresponsiveの通常文字列表現getterが必要なら追加）。

起動前の設定/承認/disabled再read、blocking準備後の再確認、registryの同じfence内のspawn/UUID登録、epoch/pane/revisionと送信前再確認を維持。管理のscreen判定・digest整合・Pending/Deniedだけのdecideというstale UI guardは維持し、承認済みを解除する操作はrevoke。低level Storeのnative Denyは同digestの以前のgrantにも勝ち、外部更新の再read/pollでrunを失効する。approve/denyの時刻はclock.utc_msのu64をそのまま保存し、ISO/UTF16へ変換しない。通常のexit/status用RFC3339表示は旧保存readerではないため維持。

accepted writeのtrackerは受付を返す前にspawnし、caller ticket/future dropで失わない。全新規admissionを止めるwrite slotはworker/commit/settlementまで保持。disable/revoke受付後のrun失効・停止と、保存後の真相再readを維持。既存IO/request worker/packet permit/子回収/32child/状態上限は変えない。

## launch
ExecutableはNative/Javascriptだけ、default resolver RegisteredがEntry.executionから絶対PathBuf/OS argvを選ぶ。cwdはProject root、UserはEntry.cwdかOptions.home_dir。既存prepare_native/prepare_javascriptとNode executable検査/環境cap除去/絶対PATH policyを再利用。Legacy variant/type/prepare_legacyを削除し、同名aliasなし。明示native program=/bin/shとargs[-c,...]は通常のユーザー指定として可能だが、command文字列から暗黙に生成しない。LaunchResolverは通常のtrusted adapter/test injection境界として残し、公開型更新を全consumerへ同時適用。

## root / Git metadata
canonical rootはUTF8・現在OS absolute・4096bytes以内・controlなし。旧UTF16長/禁止Unicode表への依存を除去する。Git補助metadataは既存64KiB read上限のままVec bytesで扱い、gitdir pointerはstrict UTF8、固定prefix `gitdir: `、末尾CR/LF除去だけで解釈し、path内と先頭/末尾のspaceを保持する（lossy置換やJS trimなし、research A9）。bareの設定はgix-config=0.62.2/default-features=false/sha1 featureのfrom_bytes_no_includesを使う。lossy:trueは余白/コメントeventを保持しない設定で、値を改変するUTF8復号ではない。boolean(core.bare)は同file内の標準解釈だけ、includeや環境/別file/外部gitは使わない。不正syntax/不正bool/超過はrootの根拠にせず、cancel/Unsupported等のoperation失敗は伝播させる。旧git_config_value APIは削除し、新しい有界bare判定helperだけを公開/試験する。

## 公開feature / 旧実行経路解除
storeはtrust+persist IO+nix、controllerはstore/process/json/getrandom。旧config featureとhost config/approval module export、protocol raw_json export/raw_value featureを削除する。全cfg/Cargo/script/試験consumerを変更し旧feature aliasを残さない。旧pure config/approval/RawJson専用oracle testとstore_common UTF16 helperは削除。未使用src/config/approval/raw_jsonやshared旧fixture/生成toolは次leafで物理削除（本体の依存解除済み・物理削除未完了を区別）。

## 検証 / AC対応
- AC1: root全consumer/feature/実行経路audit、native strict IO/saved values、既存schema拒否と非上書き、型bridge不在。
- AC2: current設定だけのisolated Config/Approval/ControllerとRust/Nodeの実子、default Registered選択、hello/panes/features/error/restart/disable/stop、設定変更時再確認（実行値以外のview等もhash対象）と外部native Denyによる失効。
- AC3: owner/mode/symlink/ancestor/finite read/root/lock/取消/保留commit/accepted tracker、既存scope/epoch/send fence/32cap/worker/lifecycleをnative試験へ維持。不正既存approvalを書き換える分岐や起動前再検査を外すfix-only負対照は、試験buildと分離しexact復元→再build→positiveを記録。
- AC4: 新coreとnative結合試験/static、重要T1taskcheck/cross/fresh final、production --config/--controller/--launchをnative schemaへ変更し既存10入口へ追加、committed外部13smoke/local task commit。残るdead artifact cleanupへ継続。
