# 仕様: 拡張設定と承認

## 概要 / 方針
元のstrict schemaとJSON/UTF16意味、承認fingerprint、保存形式を維持する。無効/未知の入力は実行側へ倒さない。共通の安全なファイルIO/commit取消はpersist責務なので独立workとして先行実装し、ここではdomain schema/storeを担当する。ファイル数十件を一度にreviewしない。

## 対象範囲
protocol raw_jsonのarray訪問/UTF16 JSON書出し、extension-hostのconfig/approval/state modelとstore/root、fixtures/tests/config smoke/docs。新規persist crateは別workで検証/deliverし、本workのstore実装に入る前に結果/公開契約を確認する。read/atomic/lockの実装をextension-hostに重複させない。

## 依拠する既存の事実
research F1–F14/A1–A5が索引。fixtures/extensions/config-approval.jsonは原典HEAD/hash/157parser/Unicode746range/15digest/8key/9lookup/10approval+9state読込。F11 atomicTimeoutProbeはtimeout後の遅延書込みを一次コードで再現した証拠。直接原典比較はrootが担当し、点検者は内部一貫性のみ。

## API / データ構造
- protocol/jsonにRawJson::visit_array_valuesとUtf16String::from(&str)、to_json_string()を追加。既存object visitor同様、構文はRawValue、childを借用する。UTF16 JSONはcontrol/quote/backslashと孤立surrogateをescapeし、有効pairはUTF8へ。独自JSON syntax validatorを作らない。
- config feature=[json,optional sha2=0.11.1]。config::parse_extensions_json(text,PathFlavor,Scope)->ConfigLoad。入力<=65536byteを要求し超過を固定エラー。ScopeはUser/Project、PathFlavorはPosix/Windows（native storeは初回Linuxのみ）。ConfigLoadはVec<ValidatedEntry>とproblem/warning。無効ならentries空。ValidatedEntryはprivate wrapperで、内容を参照するEntry getterを公開し、不正なEntryを起動可能な型へ暗黙変換しない。
- Entryはid、command/description/cwd（UTF16）、enabled/allow/onUnresponsive、tabView/viewsのtyped fields。Entryを純粋digestへ渡すことは可能だが、storeの承認操作はValidatedEntryだけを受ける。command/pathをOS文字列へ変換する際はstrict UTF16を要求する（実設定parserがsurrogateを拒否済み）。Debugはcommand/description/cwdを出さない。
- approval::entry_digest(root,&Entry)、instance_key(scope,root,id)。固定順のJSONへUTF16を書き、SHA256 hex64。tabView/viewsを黙って追加しない。
- ApprovalSetはrecords/problem、find/lookup/list。root/idは既存の制約、approved.entry/atは元schema同様のUTF16文字列を保持する。LookupはApproved/Denied/None{previous,denied_before}。approved一致を優先。signatureはmtime/size/dev+ino/ctime/mode/uidで権限/置換変更を検出する（表示用の旧文字列をwireへ出す責務は上位）。
- StateLoadはOk(順序付きUTF16 keys)/Fail(problem)。重複は最初の順を維持して除去。disabled切替はknown外non-projectを除去し、unknown projectだけから古い順に256へ削り、超過はinvalid_params。
- store feature=[config,optional persist crate/既存Tokio]。ConfigStore/ApprovalStore/StateStore/resolve_project_rootを追加。ApprovalStoreのwriteはDecideApproved/DecideDenied/Revoke/RevokeApprovedOnly。write中busyを実完了まで保持。結果はCommittedまたはCommitInProgress(PendingWrite)、errorはCancelled/TimedOut/Busy/ReadFailure/Future/LockLost/LegacyOrderingRequired等固定種別と既存相当message。callerはInProgressを追って最新recordを再読込し、取消成功や保存なしと表示しない。

## JSON/schemaの順
1. syntaxをRawValueで検証し、object fieldはUTF16 keyでlast-wins、JSと同じarray-index key→insertion順。unknown fieldはsafeKeyNameのみ、本文を診断へ含めない。
2. File/Entryのschema定義順にfirst issueを生成。string code point長（固定Zod4.6.5の挙動、D5）、id/displayのASCII regex、command trim→禁止文字、enum/bool/array/strict object、tabView/viewsの制約を再現する。array lengthエラーよりinvalid要素のissueが先。schema通過後だけduplicate id/allow/project cwdを順に確認。
3. Forbidden tableは原典Node Unicode17の746rangeを固定しbinary search。別Unicode版の推測で置換しない。trimの空白集合はJS規則で別に判定する。
4. inputは有限。未知deep subtreeはRawValueでborrow/skipし、schemaで実際に扱う深さだけを歩く。再帰Value treeを作らない。

## ファイルとroot
ConfigStoreは同じfdでfile種別/uid/mode/sizeを検査し、上限+1まで読む。BOMはfile decode時だけ除去、UTF8 fatal。userのgroup/other writeは拒否、readableはwarning。projectはresearch F5の順で.soda/root/ancestor権限とcanonical pathを確認し、groupWritableを集約する。上限後のgrowth/shortreadを試験する。

root discoveryはworkspace cwdから.git/HEAD/gitdir/bare configを走査し、gitをexecしない。explicitFolderを維持し、pathのUTF16<=1024/禁止文字を確認する。有限read/workerを使い、read不能をgit外とする箇所とcanonicalize errorを区別する。未知OSではstoreの実IOを明示Unsupportedにし、pure PathFlavorの検証と実OS成立を混同しない。

## 保存 / 共通persistへの要求
- private file readはnofollow/nonblock/regular/owner/mode/limitを同fdで確認し、bounded worker permitを実完了まで保持する。
- atomicは同じparentのprivate tempからrename、create時0600、cleanupは自分のtempだけ。fsyncの有無はAPI/試験結果で明示し、旧より強い永続保証を推測しない。
- lockはcreate-new0600/random mark。bounded/no-followで自分のmarkとidentityを確かめ、所有を失ったらcommitしない。staleはmtime/ino/contentを再確認し、他ownerのlockや置換されたlockを削除しない。
- operationはPreparing/Cancelled/Committing/DoneのCASでcancelと最終renameの権利を一意にする。cancelが先なら以降commit不可。commitが先なら開始済syscallは取り消せないため、2sの待機期限ではCommitInProgressを返しPendingWriteで結果を追う。busy/lock/workerは実完了まで解放しない。準備中の遅いread/atomic準備の後に、取消を無視して新しいrenameを始めない。
- approvalはlock後にloadし直しfuture/unreadableを上書きしない。corrupt/missingは再作成可。revokeの変更なしは書かず成功、corruptの修復は省略しない。stateは元のsession単一writer前提を明示し、同じinstanceの同時変更はserializeまたはBusyで失わない。
- 正常なstore生成のISO atはUTF16順でtrimし256件、同順位はstable。原典のUTF16 maxで選ばれた比較用stampが非ISOとなる自動trimならD3により書換えを明示拒否し全recordを保持する。read/lookup/revokeは対応する。任意外部atのICU順同等を達成済みとしない。

## 上位hostの責務 / エラー
このworkはspawnしない。hostは現在のroot/設定/承認/無効記録を起動直前に再読込し、ValidatedEntry/対応digest/approval一致/無効でないことを確認する。古いcacheだけで実行しない。承認/取消の保存が未確定なら新しい起動を見送り、取消対象runは隔離/停止する。別process/sandboxの代用ではない。問題の値やコマンドをDebug/server診断へ出さない。

## 受け入れ基準との対応 / 入力
- AC1: capture-config.mjsからの157parser oracleを全件比較。table746range全codepoint比較、境界/unknown ordering/duplicate/deep/UTF16追加tests。入力出所はresearch F1–F3。
- AC2: 原典F4–F6の同fd/metadata検査を一時dirの実ファイルで確認。fake fd growth/shortreadとroot discoveryの.git/bare/symlink/errorを比較。原典に実行副作用を追加しない。
- AC3: fixtureの15digest/8key/9lookup/10approval+9state loadを全件比較。approved優先/future Infinity/version/未知/破損/前approval/拒否を確認。F7–F9が出所。
- AC4: 原典F10–F13とatomicTimeoutProbeを入力に、共通persistの遅延read/prepare/commit/cancel/lock loss testsとstoreの同時更新/再読込/256件/ISO trim/LegacyOrderingRequiredを検証。取消後の新規commitを負対照で確認する。
- AC5: 一時dirのみのconfig→digest→承認→取消→無効→再読込のrelease config_smoke、既存8smoke、workspace checks、外部worktree、taskcheck/cross/final review。Node/native拡張は実行しない。

## 構造設計の要否
pure schema / filesystem / domain storeの責務をまたぎ、非同期workerとcommitの所有境界が増えるためarchitecture工程を挟む。共通persistを別workに切り、ここへ戻るまでpublic contractと検証根拠を固定する。
