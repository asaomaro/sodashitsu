# 仕様: 拡張の流量制御

## 概要 / 設計方針
新std module flowをrate.rs/outbox.rsに分け、時刻とserialized行を入力にする。宿主のevent loop/JSON/認証に依存させず、原典の純粋規則を比較可能にする。

## 対象範囲
extension-host/src/flow/{mod,rate,outbox}.rs、tests/flow.rs、test-support example、smoke、文書と作業方針。processの公開INPUT_LINES/BYTESを共通定数のaliasへ変更。

## 依拠する既存の事実
research F1–F6/A1–A4。原典はrateLimit.ts TokenBucket、ExtensionProcess.ts DebtBucket/send/fits/flush、protocol/extension.tsの定数。実hash/HEADと抽出hash/型消去方法はfixtures/extensions/flow-control.json、生成scriptは現work capture-flow.mjs。Rust側はprocess/mod.rs:223。

## API / データ
- Rate::new(per_sec:u32,burst:u32)->Result<Rate,InvalidRate>。0を拒否。public定数REQUEST_RATE、INPUT_BYTE_RATE、TOTAL_INPUT_BYTE_RATE、STDERR_BYTE_RATE、MIN_CHUNK_CHARGE=1024、PUMP_LINES=16、PUMP_MS=8、BAD_LINES_MAX=20、OUT_QUEUE_LINES=512、OUT_QUEUE_BYTES=8MiB。
- TokenBucket::new(Rate)、take(now_ms:u64,n:u32)->bool、refund(n:u32)。DebtBucket::new、consume(now_ms:u64,n:u32)->u64待機ms。内部tokens:f64,last:Option<u64>。差分msをfloat化してrefill。時刻逆行/同時刻はrefill/last更新なし。待機はceil、u64へ飽和。
- Outbox::default、enqueue(text:String,delivery:Delivery)->Result<Enqueued,InvalidLine>、front(&mut self)->Option<&str>、ack_front()->Option<String>、stats()->Stats。DeliveryはRequired/Droppable/Panes。EnqueuedはQueued/Replaced/Dropped/StopRequired。Statsはlines/bytes/pending_drops/stop_required。

## 振る舞い / 不変条件
1. bucketは旧式の計算順を維持し、拒否したtakeは量を消費しない。refundは上限へclamp。入力domainは非負ms/u32、現実のJS精度領域を対象にする。
2. LFを含む行はInvalidLine、無変更。bytesはUTF8長+1。Requiredが入らなければStopRequiredをstickyにし、以後enqueueもStopRequired。hostは停止し、成功として続けない。
3. Panesの既存要素があれば同じ位置で置換。置換後8MiB超なら新値だけDropped、旧値を維持。置換は通常pending dropに数えない（原典）。
4. 新規追加はfitsまで古いdroppableを除去。内部drop markerならmarker.countをpendingへ回収。それでも入らなければdroppableはDropped/requiredはStopRequired。drop数はu64飽和。
5. 受付/置換成功時とfront取得時、空きがあればpending dropを内部markerとして末尾へ追加してpendingを0にする。文字列はLF無しの{"type":"ext.dropped","count":N}。そのmarkerもdroppable。
6. frontは所有を残す。呼出側はprocess.try_send_line(front)受付成功時だけack_front。Fullなら保持、Closed等なら停止。独立queueはそれぞれ512行/8MiBなので結合最大16MiB+作業buffer。OS/RSSの上限達成とは扱わない。

## エラー / ドメイン
InvalidRate/InvalidLineは固定情報のみで内容をログしない。queueはJSONや権限を検証せず、Panes policyとserialized型の一致は将来hostの責任。u32量/非負時計に制約することで負の課金/NaNによる迂回を導入しない。実体IDは追加しない。

## 受け入れ基準対応 / 入力の出所
- AC1: 入力はF1/F2の原典oracle8trace×220操作。Rustで同じ戻り値を比較。0rate拒否/極端値はRust独自domainテスト。
- AC2: 入力はF4/F5のqueue oracle4trace。512/8MiB境界、UTF8+LF、marker再破棄、coalesce過大置換はRust独自テストで各操作後statsを確認。
- AC3: 入力はRequiredで513行、混合droppable、前面保持/ack、sticky停止のテスト。exampleで実Node/native経路にfrontを渡して実通信を確認する。
- AC4: 入力はworkspaceチェック、外部worktree smoke、新exampleと既存4本、taskcheck/cross/final review記録。最新利用者のcommit/継続方針はAGENTSと親decisionsへ記録。

## 複雑度
既存process境界の前の同期計算/queueだけで、新service/persist/並行ownerは無い。全体architectureを変更しないので追加architecture工程は省く。
