# 決定記録

## D1: current packageの作成/検査を先に独立sliceで確立する
- 背景: Node SDKを85b59cdでlocal deliverし、親T7のcurrent package/業務servicesは未完了。manifest/bundleとfilesystem作成、導入台帳/登録変更/失効を一度に扱うと複数の永続責務が跨る。
- 決定: 本workはRust/nativeとNodeを含む現在manifest/bundle・作成/検査CLIへ限定する。導入/有効化/削除は本契約に依存する次workで継続し、全体のscopeを削減しない。full/autonomous、root実装と独立点検、task local commit/途中push無し。
- 理由/影響: 旧Node manifestの再現/readerではなく現在登録へ結線可能な新規利用向けの単一契約を作る。source読取と出力の安全性/有限性はresearchで確認し、数十fileを超える場合はtasks前に再分割する。requirementsで未提供installを明示し、leaf deliverでは止まらない。charter/backlogの出自は無し。

## D2: 小さい厳密JSON headerとraw payloadの新containerを採用する
- 背景: 現在の厳密JSONは8MiB最大（research F3）、native binary配布には8MiB/file・32MiB/containerを扱う。旧JSON+Base64形式との一致は不要。
- 決定: version付き8byte magic+u32 header長、最大128KiBの厳密JSON headerと最大32MiB全体のraw files。新crateのpure検証/optional IO、既存persistのCreateOnly/settlementを再利用しCLI pack/inspectへ接続する。
- 理由/代替案: 通信JSONのglobal上限拡大・新archive/解凍依存/旧readerを不要にし、有限offset/hash/現在Entry bindを直接検証できる。圧縮/署名は提供しない。複数sourceの同時snapshotやatomic publishのfsync durabilityは主張しない。
- 影響: 単一current schemaだけを実装、導入/台帳/有効化等は次work。資源/状態/IOが複数moduleを跨るためarchitectureを挟む。human gateは既承認autonomous方針で置かない。

## D3: 4実装taskと正式受入taskを分ける
- 背景: manifest/bind・container・IO・CLI driverの各所有を段階検証し、最終committed外部試験とreviewをcode commit後に行う。約18–23product filesで一つの可搬作成/検査slice。
- 決定: T1–T4を各重要taskcheck/検証後local commit、T5はtest/review/deliverで消化する。coding承認時はtasks_done4でT5未チェックを正とし、実体無しの点検をtaskcheck母数へ足さない。subtask化しない。
- 理由/影響: 7ACのcoverageを維持し、全体cross/fresh finalと外部21smokeを正式着地条件にする。導入/台帳/管理・servicesへの未完了継続はD1と親T7に残す。

## D4: source/outputのliteral末尾と実IO待機を具体化する
- 背景: actual回帰試験でsource根のslash/dotによるsymlink判定回避と、存在しないoutput/.の通常file公開を検出。private paused-clock試験2件はblocking ownerの存続中に自動clock進行を待って停止した。
- 決定: source.componentsでlexical末尾を除いてroot symlink判定し、outputのliteral leafとfile_nameを照合して別名化を拒否する。末尾以外の利用者明示dot表記は維持する。clock原典をroot照合し、gate保持中はfutureを一回pollして未成立を観測する。source/出力回帰は修正前FAILEDを保存。
- 理由/影響: packageのroot/非置換保証を具体化するだけでcurrent schema/AC/scopeは変えない。文書点検roundはresetせずT3点検と最終reviewへ渡す。hash共有とTokio照合でunplanned_lookups累計2。

## D5: local CLIのsignal/期限と実effectを分離して保持する
- 背景: T4 actual commit内の期限試験が修正前に0/期待124でFAILED。Tokio signal原典もreceiver dropがOS handler復元ではないと説明する。
- 決定: PendingWriteのactual終端を待ち、deadline分類は124、explicit SIGINT/TERMは130/143のままactual effect/cleanupを出力する。setupを受付前へ固定し、plugin一命令processだけでsignal登録する。現在GNU Linux以外は未対応を明示し、既存認証/debug経路はprivate module分岐を通さない。
- 理由/影響: local file公開を結果不明/中断から成功へ丸めず、accepted IOを失わない。実SDK payloadと独立Python hash照合、恒久--package-formatを21本目へ追加。全体のinstall/台帳/サービスは未完了、途中push無し。coding追加探索はTokio signalで累計3。

## D6: 外部21smoke/fresh finalを通し導入管理へ継続する
- 背景: d6a1e35のcommitted別worktree/別targetで206unique/全21smokeが通過し、config exact SHA169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71cを復元、fresh final R1指摘0件。
- 決定: T5を正式工程で消化し本sliceをlocal deliver、親T7は未完了として直ちに導入/台帳/有効化/削除と起動前検証の要件へ進む。途中push/PR/履歴書換え無し。
- 理由/影響: remote未登録・tracker noneで外部着地先比較は省略、base85b59cdからfeature枝上の本変更はmainへ未着地。新users向け単一形式だけを扱い、旧reader/初回移行は追加しない。OS実機/正式資源比較は親へ残す。
