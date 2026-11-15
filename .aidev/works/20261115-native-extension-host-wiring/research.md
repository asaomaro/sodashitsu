# 調査: native host直接接続

## root一次確認 / 実装アンカー
- A1: src/store/config.rs全体。有限same-fd/owner/mode/symlink/ancestor/canonical検査は通常機能。decodeだけが旧ConfigLoad/parse_extensions_json/PathFlavor/BOM除去に結合。新ConfigLoad(Vec<native Entry>/problem/warning)を同moduleで定義し、native Document::parse(bytes,scope)を直接使える。
- A2: src/store/approval.rs全体とstore/mod.rs。Snapshot/Mutation/Read/ApprovalSet/Utf16/旧日時/LegacyOrderingに結合、既存corruptを空へ修復している。WriterGate/host pool/lease/read-under-lock/verify/PreparedWrite/commit/settlementは安全な通常機能。新ApprovalLoad{document:trust::Document,problem}、native Change/u64へ直接切替。missing以外は非上書き。shared utf8 BOM helperは不要になる。
- A3: controller/actions/reconcile/model/ports/pump/runtimeのentry/digest/allow/clockと全rg consumerをroot確認。Entry直接getter、trust fingerprint/instancekey/Lookup/Decision、数値at_msに切替できる。screenガードとdecide Pending/Deniedのstale UI判定は通常機能として保持（承認済みの解除はrevoke）。外部のnative Deny更新は再read/pollで失効する。write trackerのspawn-before-return/slot/Uncertain/settlement、scope epoch guardは変更しない。
- A4: launch.rs prepare_*、runtime Executable/Legacy/Options/prepareを直読。defaultをRegistered resolverへ置換し、native Entry.executionをOS PathBuf/argvへ写して通常prepare_native/prepare_javascriptを使う。Legacy variant/resolver/prepare_legacyを削除。明示Native /bin/sh argvは通常プログラムとして許可し、暗黙shellは作らない。
- A5: store/root.rs全体。旧JS空白集合/first-key/malformed-section再現、lossy UTF8、UTF16 root長/禁止表が残る。canonical rootはnative UTF8 4096bytes/control拒否、一覧はBTree標準順へ。有限read/補助metadata64KiB/取消伝播は維持し、Git設定部分は標準Rust parserへ置換できる。
- A6: host lib/Cargoとprotocol lib/Cargo、tests全rg。旧config/approval公開moduleとfeatureを解除、store/controllerはtrustへ直接依存。旧pure config/approval oracle試験はnative core試験があり削除。protocol raw_json公開とraw_value featureを解除し専用testは削除、store_commonのUTF16 fixture helperも削除。未使用src/config/approval/raw_jsonとshared旧fixture/toolの物理削除は次leafに分ける。
- A7: tests config_files/project_root/approval_storeは旧oracleと通常IO/permission/lock/取消が混在。native手製へ置換し通常境界を保持。controller_files/runtime/model、pump/runtime unit helpers、launch_nodeとexamples config/controller/launchが型/設定consumer。実子/再read/race/所有/停止の既存試験は更新して残す。
- A9: [Git公式setup.c read_gitfile_raw](https://github.com/git/git/blob/master/setup.c)をroot直読。gitfileは固定prefix `gitdir: `、末尾CR/LFだけを除き、path自体の先頭/末尾spaceを保持する。新helperもUTF8とこの形だけを扱いJS trimを入れない。
- A8: scripts/smokeの--config/--controller/--launchは既存隔離production導線。native schemaへ直した後native10入口に追加し13入口を外部committed worktreeで検証できる。

## Git標準 / parser選定（root原典確認）
[Git公式設定仕様](https://git-scm.com/docs/git-config#_syntax)を確認。通常の空白・引用・section・bool・最後の値を扱い、旧Node独自解釈を再現しない。[gix-config 0.62.2 API](https://docs.rs/gix-config/0.62.2/gix_config/struct.File.html)とlocal取得したcrateのfile/init/mod.rs/types.rsをroot直読し、from_bytes_no_includesはparse eventsから構成しinclude IOを行わず、lossy optionはコメント/余白eventだけを捨てることを確認。

独立/tmp probeで同名変数/true synonyms/implicit bool/引用/sectionを検証、56017bytes（約54.7KiB）・7000sectionの入力でも成功。default-features=false単独はhash kind未指定でcompile失敗したためsha1 featureを指定（Git parser型の要件、承認hashは引き続き別のSHA256）。raw research-git-probe*.txt。release薄LTO/debuginfo stripの独立実行体646792bytes、単発peak RSS4608KiB、0.00s。これはLinux helperのmicroprobeで、製品PSS/Node正式比較の合格ではない。入力を64KiBへ制限し、parserは値だけ読みdropする。API/featureをprobeで確定し、productionでは版を固定する。

## 実現性 / 注意 / designへ
producer/consumerは新coreが既に独立検証済み。残る接続変更をatomicに行い、旧型adapter/feature aliasは作らない。元repo/実state/稼働環境は触らない。root/permission/IO/actor所有の正常機能は継承し、旧origin oracleを受入にせずnative正負/実子/負対照へ置換。Git includesは追わず、metadataとgitdir pointerのreadは有界、gitをexecしない。未使用旧artifactは接続後の単独cleanupへ分け、親T2は未完了としておく。
