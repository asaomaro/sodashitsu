# 仕様: 拡張の受信流量とログ

## 概要 / 方針
既存processの有界IO task内へ明示的なrate policyを追加し、同期ログ部品を分離する。追加の無限queue/taskは作らない。原典の現在chunk処理→次read待機と行bucketを再現する。低level spawnの既存挙動を維持し、spawn_limitedで新しい制御を選ぶ。

## 対象範囲
extension-host process/{mod,linux,io,limits}.rs、logs.rs、tests、実fixture/smoke、関連docs/config。原典固定sourceと既存flow定数はresearch F1–F5/A1–A5。

## 依拠する既存の事実
research F1/A3のonStdout/pump、F2/A3のonStderr/log、F3の45trace oracle（fixtures/extensions/stderr.json）、F4/A1のreadサイズ/packet所有/取消、F5/A2の桶。元source commit/hashはoracle内。既存spawnはrateを持たないので、defaultで制限したとの主張はしない。

## API / データ構造
- std logs: LogBuffer::default、push(&[u8])->Result<(),LogError>（1入力4096byteまで、超過/EOF後は無変更で拒否）、finish()（繰返し可）、snapshot()->LogSnapshot{lines:Vec<Vec<u16>>,dropped:u64}。UTF16を維持する。Debugに本文は出さない。上限200行/4096units、carryは4095units以下、pendingUTF8は3byte以下。snapshotは最大201行の有限複製。
- process feature: SharedInput::new()はglobal8MiB/s burst16MiB、with_rate(Rate)は試験/明示調整。Cloneは同じArcのepoch/Mutex<DebtBucket>を共有。Tokio Instantで同一時計を使い、lockはconsume中だけでawaitしない。
- ReadLimits::standard(shared)はstdout2MiB/8MiB、stderr256KiB/1MiB、行50/100。new(stdout,stderr,requests,shared)で正のRateのみ指定可能。spawn_limited(LaunchSpec,ReadLimits)は既存spawnと同じProcessを返す。既存spawnはlowlevel無制限のまま。
- 内部BytePacerはmax(n,1024)をread受領時点で課金。stdoutのみ共有totalも課金しwait=max(local,total)。現在chunkを処理後、次read前に残る時間を待つ。stderrは自分のbucketのみ。epochとclockのoriginはsharedへ合わせる。
- 行pacerはTokenBucketから1枠取ってからpacketを送る。枠なしはceil(1000/per_sec)ms待機して再試行し、item/permitは保持。16行または8msでyieldする。

## 所有 / 非同期の振る舞い
既存stdout/stderr taskがpacerを1個ずつ所有。sharedは短い同期Mutexのみ。待機はcancel watch、tx.closed、timerをselectし停止/consumer破棄を優先する。閉鎖時は既存ConsumerClosed経路、cancel時はfalse。mutexのpoisonは状態を回収して有界性を維持する。byte待機はdeadlineで計算し、chunk処理/queue待ちに費やした時間を二重に待たない。異常に大きな待機は短いsleepの繰返しで扱い、deadline加算overflowを起こさない。

stdoutはLineReader/byte permit/64packetの既存所有を変更しない。ログはhost consumer向けの独立部品で、今回transportのstderr packet形式を変えない。fixture consumerがpacketを保持したままLogBuffer.pushしてreleaseする。登録/承認/JSON routing/restartまで繋いだhost完成とは扱わない。

## ログの詳細
Node一次実装（research追加原典確認/D3）に合わせ、末尾leadの広告幅2/3/4で不完全suffixを保留する。完成列とfinish時の保留列はRust lossyで復号する。意味上invalidでも広告幅が未完なら即置換せず保留する。復号文字列をUTF16unitsにし、carryへ加えた後、全改行を先に切り出す。各完成行のbad charsを?へ替えて4096unitsで切る。その後の無改行carryを4096unitsごとにringへ入れる。ring200を超えれば先頭除去しdroppedを飽和加算。途中carryもsanitizeしてsnapshotへ付加。surrogateペアの境界切断も元JS通りunitを保持する。BOMは除去しない。

## エラー / 限界 / ドメイン
固定エラーだけ返しpayloadをloggerへ出さない。rateはOS sandboxではなく、既存approvalの代わりにしない。上位hostは必ずstandard policyと共有totalを選ぶ必要がある。Windows/macOSは既存同様Unsupported。rawUTF16のJSON送信/表示正規化は後続境界。実RAMや製品全体のCPU予算達成を宣言しない。

## 受け入れ基準との対応
- AC1: 原典F1/F2のread順とflow fixtureの定数を入力に、Tokio paused clockのpacer/実IOテスト（非改行、最小課金、行枠、共有total、stderr）で待機境界を比較。
- AC2: 既存process所有テストに加えて、同じ低rate IOテストのcancel/receiver閉鎖、実Node/native child停止/回収とbuffer boundsを確認。
- AC3: 原典45trace oracle全step（UTF16units/dropped）比較、4096byte超過/EOF後拒否、200×4096unit ringの保持量テスト。入力はcapture-logs.mjsとfixtures/extensions/stderr.json。
- AC4: 新input_smokeと既存7smoke、workspace fmt/clippy/test/release、外部worktree起動確認、taskcheck/cross/final reviewを通す。task別commitし継続。

## 複雑度
既存のIO owner/queue/cancelを維持し、bucketをtask-localへ追加するだけで新service/task/永続状態は無い。全体architectureのprocess責務内なので独立architecture工程は挟まず、この所有節で差分を固定する。
