# 調査: native拡張stream

## root一次確認 / 実装アンカー
- A1: src/lines.rs LineReader push/add_tail/next_item。BOM除去とchunkごとのtail overflowは旧挙動。実consumerはprocess/io.rs stdout（64KiB read→push→全drain）と診断CLI default。custom new(max)は旧tests/oracle.rsだけ。completed queueはcaller責務で、processが読み出しごとにdrain/逆圧する。新実装でもlazy segmentsを使い、巨大pushから行ごとの巨大queueを先に作らない。
- A2: src/logs.rs LogBuffer/trailing_incomplete。Vec<u16>・4096UTF16・Node StringDecoder特有の不正prefix待ちを保持する。普通の安全表示・chunk4096/200行・EOF tail/finish/Debug非漏洩は保持すべき機能。
- A3: rgでLogSnapshot全型consumerはcontroller/runtime.rs log_bytes/retained_log_tests、tests/controller_runtime.rs log比較、examples/input_smoke.rs/controller_smoke.rs。controllerは容量8MiB/件数32/LRUを保持し、現計算はVec<u16> headerとcapacity*2。Stringへ更新が必要。
- A4: tests/oracle.rsはextension-lines.json、tests/logs.rsはextensions/stderr.jsonの旧比較専用。両者をnative試験へ置換。CLI tests/lines.rsはnative通常入力へ既に変更済み、scripts/smoke_lines.pyは旧fixture読取なので直接置換する。共通旧fixture自体と索引は親T3で一括撤去するまで未使用履歴として残す。
- A5: process/io.rsのOUTPUT_BYTES queue permitはLineItem.bytesのmax(1)をacquire_many_ownedする。新TooLong通知値をboundedな閾値に固定して巨大discard量をpermitへ流さない。reader IO所有・process cleanupは触らない。tests/process.rsはRust/Nodeの隔離fixture、partial UTF8・raw stderr・逆圧/停止を検証できる。process/ioのunit群とcontroller retained_log_testsもscoped実行可能。
- A6: input_smokeは標準diagnostic/操/invalid/sanitize/tailを確かめるがString::from_utf16で結果を変換するため直接Stringへ更新。controller_smokeもString::from_utf16_lossyを除去する。Rust/Nodeは通常の拡張実行であり移行処理ではない。

## 設計へ
stdoutはchunk分割不変、LF/CRLF/strict UTF8、BOMを保持。tailはmax+1byte（CRLFの最後のCR用）以下。TooLongは最初の確定超過で1回、bytesはmax+1の下限通知、LFまでdiscard。その後復帰。maxは1..4MiBだけをResultで受理し、u32 queue permitへ安全に渡す。

stderrはstd::str::from_utf8のvalid_up_to/error_lenで標準UTF8の未完だけ最大3bytes保留、invalidは置換文字。String行をbyte境界4096で文字を割らず分割、200行ring。newline/長行境界の重複空行を避けつつ通常の空行を保持。ring+未完tailで最大201行。String capacityをcontrollerへ計上する。

## 残る領域
request/reply/config/approval/state等のUTF16/ECMA、旧登録adapterは親T2次leaf。端末/共通旧fixture資料はT3。実service結線と正式性能は未完了。
