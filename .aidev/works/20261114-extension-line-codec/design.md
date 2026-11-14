# 仕様: 拡張の行codec

## 概要

stdのみのsodashitsu-extension-host crateにlinesを追加し、既存LineReaderの観測を維持する。
crate名は将来のhost用だが、この段階ではspawn/認証/JSON validationは実装しない。

## 設計方針

VecDeque<Segment>とtail Vec、discarding flagを持つ。pushは完成segmentをqueueし、next_itemで取り出す。
queue全体の制限はhostが担うため、ここで独自のdrop/拒否を追加しない。
tail超過時は入力を複製せず、累積長のTooLongをqueueしてtailを破棄する。

## 対象範囲

crates/extension-host、workspace/lock、crates/sodactl、fixtures/extension-lines.json、scripts/smoke_lines.pyとsmoke設定、docs/compat.md。
合わせて利用者の計画停止承認を全体requirements/design/architecture/tasks/policyへ反映し、整合をreviewする。

## 依拠する既存の事実

- source-manifest.jsonのrootにある packages/server/src/extensions/lineReader.ts のLineReader/heldBytes/push/addTail/nextを主担当が直読した。
- 同root packages/protocol/src/extension.ts EXTENSION_LINE_MAX_BYTESは4MiB。
- 148ケース/2199stepは同ソース直接実行結果のfixtures/extension-lines.json。CR境界/BOM/不正UTF8/超過復帰も記録。
- 既存CLIのinput/runはcrates/sodactl/src/main.rs。file/hex/16MiB+1 bounded read、stdout/stderr/終了コードがある。
- 新規crateの既存Rust実装はない（crates配下はprotocol/sodactlのみ）。

## インターフェース / データ構造

```text
DEFAULT_LINE_MAX_BYTES = 4 * 1024 * 1024
LineItem = Line{text:String,bytes:usize} | TooLong{bytes:usize} | BadUtf8{bytes:usize}
LineReader::default() / new(max_bytes:usize)
push(&[u8]); next_item()->Option<LineItem>; held_bytes()->usize
```

SegmentはBytes{data:Vec<u8>,position:usize}かMark(LineItem)。held_bytesはtailと未消費segment bytesの合計で、markは0。
空白行/CRを消費した量とqueueの順序もoracleと照合する。

CLIは `sodactl compat line-inspect --file PATH` / `--hex HEX` を追加する。
既存frame-inspectのfile/hex parserと16MiB制限/IO1/InputError2を共有する。
line-inspectは入力を1chunkとしてdefault readerへ渡し、各結果を1行JSONでstdoutへ出す。
Lineは{kind:"line",text,bytes}、TooLongは{kind:"too_long",bytes}、BadUtf8は{kind:"bad_utf8",bytes}。
framingの異常も結果なのでexit0。未完成tailは報告せず、EOFでflushしない。上位process停止の再現とは扱わない。
stdoutはイベントごとに書き、イベント全体をJSON配列にまとめてメモリへ保持しない。

## 振る舞いの詳細

1. discarding中は最初のLFまで捨てる。なければ終了。あれば後続を通常処理する。
2. 最後のLFまでをtailと結合して完成segmentへ。残りはtailへ加える。
3. 改行なしtailがlimitを超えたらTooLong{その時のtail+chunk長}をqueueし、tailをclearしてdiscardingへ。
4. next_itemはqueue順に処理。行末CR1つ除去→長さ判定→blank判定→strict UTF8/BOM除去。
5. UTF8不正はBadUtf8。先頭BOM1つだけ除去するがbytesはCR除去後の元bytes数。
6. EOF専用APIは作らない。未完了tailはnext_itemで返さず、後続pushがあれば継続できる。

## ドメイン固有の考慮

JSON parse/version/request validation/流量/逆圧/scope/承認/停止/restartはhostの後続work。
別processであることをsandboxと扱わず、行codec完成を拡張機能全体の移行完了としない。
新規CLIは診断専用であり、実利用の既存sodactlへ置換しない。
計画停止の回答は初回移行方針だけに適用し、今のlive serverは操作しない。
性能予算は全体designを維持。本部分のgolden成功を性能改善とは判定しない。

## エラー処理 / 異常系

protocolの異常はLineItemとして扱いpanicにしない。壊れたUTF8をlossy置換しない。
空白以外の制御文字はlineのtextに残し、JSON validationへ判断を委ねる。
CLIはbad_hex/usage/入力過大=2、IO=1、write失敗=1。frame-inspectの契約は変更しない。

## テスト方針

fixtureの各push/next/drain後にitemsとheldBytesを比較する。4MiB入力descriptorはrepeatで展開しfixture自体を巨大化させない。
CLIはdefault readerのfile/hex、bad_utf8/too_long/未完了tail/IO/共有上限を実binaryで確認。
既存binary oracle/CLI testsも再実行。fmt/clippy/test/releaseと外部worktreeのsmokeを通す。
smokeCommandsには既存frame smokeに加えline smokeを登録し、実binaryを検証する。

## 受け入れ基準との対応

- AC1: 入力は現行source-manifest/captureのfixtures。全2199stepのitems/heldBytesをRustと照合する。
- AC2: 入力はfixtureのnamed/random/既定4MiB境界。strict/BOM/超過復帰/未完了EOFと分割順を検証する。
- AC3: 入力は同fixtureのdefaultケースと一時file/hex。実CLIのJSON/exit/既存frame診断の回帰を確認する。
- AC4: 入力はworkspace/script/docs。fmt/clippy/test/release/隔離smoke/独立reviewを記録し、host領域は未実装と明示する。

## architecture 判定

全体で定めたextension-host境界内の行切り出しcodecと薄いCLI adapterなので、新たなarchitecture工程は省略する。
