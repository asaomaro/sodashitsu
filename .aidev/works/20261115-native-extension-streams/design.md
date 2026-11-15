# 仕様: native拡張stream境界

## 方針 / 対象
旧Nodeのdecoder/UTF16 slice/chunk境界を削除し、標準UTF8とバイト容量へ直接置換。lines/logsと全型consumer、native試験/release導線を一緒に更新する。JSON値/登録形式は後続leaf。

## 依拠する既存の事実
research A1–A6: lines.rs、logs.rs、process/io.rs stdout、controller/runtime.rs log_bytes/retained_log_tests、tests/logs.rs/oracle.rs/process.rs/controller_runtime.rs、examples/input_smoke.rs/controller_smoke.rs、scripts/smoke_lines.py。通常process所有とqueue permitは既に実装されており変更不要。新しいstream仕様はこの文書で定義する。

## stdout行API / 状態
LineReader::new(max_bytes)->Result<Self,LineError>、maxは1..DEFAULT_LINE_MAX_BYTES（4MiB）だけ。Defaultは既知4MiB。旧new戻り値aliasは作らない。LineItemとheld_bytes/push/next_itemは通常のframing APIとして維持し、内部はlazy byte segments＋tail＋discarding。pushはchunkを所有queueへ置くだけ、completed行の巨大な事前queueを構築しない。callerの入力queue上限/逆圧責務は維持。

next_itemはLFまでsegmentsを順に消費し、未完tailを保持する。LF直前のCRだけを除去し、ASCII space/tab/CRのみの空白行は無視。UTF8はstrictでBOMをそのままStringへ含める。不正はBadUtf8{bytes}、通常Line{bytes}は終端LF/最後のCRを除いた実byte長。

tailは最大max+1byte（最後のCRが次のLFと組む可能性）まで、文字列として途中decodeしない。行の確定超過を検出したらtailを捨て、TooLong{bytes:max+1}を1回返す。これは実全長でなく「少なくともmax+1bytes」の下限通知。次LFまでdiscardし、その後復帰。同じデータならpush分割とnextのタイミングでLineItem列が変わらない。末尾LFなしの正常tailは完成行へ救済せず、reader dropで捨てる。超過はLF未到達でも通知できる。

このTooLong値は4MiB+1以下なので既存のprocess stdout byte permitを超過しない（research A5）。read/packet所有/逆圧/停止は変更しない。held_bytesは未消費segments＋tailのbyte数で容量そのものではない。

## stderrログAPI / 状態
LogSnapshot.linesはVec<String>へ直接変更。LOG_UNITSを削除しLOG_LINE_BYTES=4096を公開。LOG_CHUNK_BYTES=4096、LOG_LINES=200。push oversize/finish後の拒否は状態を変えない。Debugは内容を出さない。

標準UTF8のデコーダーはstd::str::from_utf8のvalid_up_to/error_lenを使い、valid部分をchar単位で処理、invalidの確定部分はU+FFFD、未完のvalid prefixだけ最大3bytesを保留する。EOFの未完は通常の置換文字1つ。NodeのStringDecoder境界は再現しない。全byte列のlossy復号結果はchunk分割に依存しない。

LFで行を確定、他の制御文字とU+202A..202E/U+2066..2069は`?`にする。BOMを特別扱いしない。sanitize後のcharを足すと4096bytesを超える場合は現在行を先に確定し、文字を次行へ置く。UTF8文字を分断しない。ちょうど4096で確定した直後のLFだけは重複空行を作らず、普通の空行は保存する。finishは保留復号とtail保存、冪等。

ringは200行、先頭を捨てるたびdroppedをsaturating加算。snapshotはring＋非空tailの最大201行、各4096bytes以下。finish後は最大200行。Stringの保持容量も各4096以下に収める。

## controller / 全consumer
log_bytesはVec<String> header capacity＋各String capacityのbyte数へ変更（UTF16*2なし）。retained総量8MiB/最大32件/LRU/evicted dropped通知は維持。ASCII4096×200行の試験は新容量に合わせ12件投入→10件保持を確認。String型をinput/controller examplesとcontroller_runtime試験へ直接反映する。旧型への変換adapterを置かない。

## 検証 / 導線
旧line/stderr oracle試験を削除し、UTF8/CRLF/BOM/不正/partial/上限/復帰を全splitや1byte chunkでnative比較、logのinvalid/Unicode/制御/長行/ring/tail/拒否/Debugを検証する。process IO unitと隔離fixture integration、retained_log_testsを必要な範囲で実行。型更新後の全workspace compiler checkも行う。

production stream_smoke example（default featureだけ、memory内）を新規追加し、line/logを通す。scripts --streamsを登録、--linesはnative Python diagnosticへ直接置換して旧fixture引数を削除・登録する。auth/domain/framesも含むcommitted外部smokeとfresh final。docs/extensions-streams.mdをcurrent資料、docs/compatの旧line/log節はcurrent資料へ誘導する。共通旧fixture資料は親T3まで未使用履歴、現行test/runtimeは参照しない。

## エラー / 所有
LineErrorはInvalidLimitのみ、LogErrorは既存TooLarge/Finishedの固定分類。error/Debugへ内容を出さない。入力queue/実processはcallerの既存permit/cancel所有を維持する。snapshot/logは認可機能ではなくtrusted controllerへ渡す資料。

## AC対応
- AC1: 手製UTF8/CRLF/BOM/invalid/partial/limit/recovery入力を異なる分割でpush/drainしLineItem列を比較。constructor正負、tail byte上限、BOM不変を検証。
- AC2: 手製byte列と標準lossy結果、Unicode境界/長行/制御/保持件数/finish/拒否/Debugをnative testsへ用意。
- AC3: research A3/A5/A6の全consumerを更新、retention/LRUとprocess IO/隔離Rust+Node transport/stopのscoped検証、全workspaceコンパイル。
- AC4: 旧専用oracle参照不在audit、production memory example/CLI line入口、外部committed smoke、taskcheck/cross/fresh final/local commits、次JSON/configへ継続。

## 構造評価
既存stream utilityとその型consumer/容量式だけを変更し、新規runtime component/所有関係を追加しないためarchitecture工程は追加しない。重要な容量/packet所有はtaskcheckとfresh finalで点検。
