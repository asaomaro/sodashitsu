# 仕様: Rust binary codec と診断 CLI

## 概要

std のみの `sodashitsu-protocol` library と、serde_json を出力に使う `sodactl` 診断 binary を作る。
Rust1.100.0/edition2024を固定し、依存はCargo.lockへ保存する。server/PTYは起動しない。

## 設計方針

- decodeは borrowed raw bytes + Cow<str>。UTF-8が有効なら借用し、不正なら置換して確保する。
- BOMは文字列対象の先頭EF BB BFを1つだけ除去してからlossy decodeする。
- encodeはpaneIdのUTF-8 byte長を検査。snapshot寸法のRust APIはu16、文字列はstrに限定する。
- 既存のheader検査順/RangeError文言を維持する。raw入力/出力は文字列へ変換しない。
- CLIは新しい開発用 `compat frame-inspect` のみ。既存CLIの機能を実装済みと表示しない。

## 対象範囲

Cargo.toml / Cargo.lock / rust-toolchain.toml、crates/protocol、crates/sodactl、fixtures、scripts/smoke、docs/compat.md。
既存repoとstateは変更しない。新規Rust実装で依拠する既存Rustコードは該当なし（新規repoでCargo/crates未存在を確認）。

## 依拠する既存の事実

- 現行codec: `/workspaces/sodashitsu-main-live-assistant-agents/packages/protocol/src/frames.ts:19` encodePaneIdHeader、`:37` encodeSnapshotFrame、`:66` decodeFrame。
  source SHA256はfixtures/binary-frames.json。decode288/encode12ケースは同ソースの直接実行結果。
- BOM/不正UTF-8と検査順: fixtures/binary-frames.json の id-bom, snapshot-double-bom, unknown-truncated-id 等。
- 元のUUID制約は全体AGENTS.mdのdomain規約。codec自体はframes.tsにUUID検査がないため空ID等を拒否しない。

## インターフェース / データ構造

```text
Frame<'a> = Output{pane_id:Cow<'a,str>,chunk:&'a[u8]}
          | Input{pane_id:Cow<'a,str>,bytes:&'a[u8]}
          | Snapshot{pane_id:Cow<'a,str>,cols:u16,rows:u16,text:Cow<'a,str>}
decode_frame(&[u8]) -> Result<Frame, DecodeError>
encode_output_frame(&str,&[u8]) / encode_input_frame(&str,&[u8]) -> Result<Vec<u8>, EncodeError>
encode_snapshot_frame(&str,u16,u16,&str) -> Result<Vec<u8>, EncodeError>
```

DecodeErrorのDisplayは `frame too short`, `frame truncated (pane id)`,
`frame truncated (snapshot header)`, `unknown frame type: N`。
EncodeErrorのDisplayは `pane id too long for frame header: ID`。
Rustの型名はCLIのerrorへ出さず、互換のnameはRangeErrorにする。

CLI:

```text
sodactl compat frame-inspect --hex HEX
sodactl compat frame-inspect --file PATH
```

フラグは1つだけ、追加引数はusage error。--helpはusageをstdoutへ出しexit0。
hexはASCII hexadecimalのみ、空白/奇数/不正文字を拒否する。
fileはraw binary。入力は最大16 MiB（診断CLIの制限でありwire/libraryの新制限ではない）。
fileはlimit+1までのbounded readで判定し、metadataの事前sizeだけに依存しない。
stdoutは1行JSON。Outputは{type:1,paneId,chunk:[bytes]}、Inputは{type:3,paneId,bytes:[bytes]}、
Snapshotは{type:2,paneId,cols,rows,text}。fieldの順序は比較対象外、値は比較対象。
エラーはstderrへ{error:{name,message}}を1行JSONで出しstdoutは空。
終了コードは正常0、IO1、入力/codec/usage2。
名前はcodec RangeError、hex/引数/上限 InputError、IO IOError。
ユーザーのfileパスは診断に必要な範囲でのみ出し、token/実会話を入力として採取しない。

## 振る舞いの詳細

decodeは長さ>=2→ID全体存在→ID文字列→型分岐→snapshot header>=4の順。
BOM除去は各文字列対象だけ。OUTPUT/INPUT bodyは0xFF等も不変。
正常UTF-8/byte長255/geometry0や65535/空bodyを許可する。
encode APIはRustの有効UTF-8/u16定義域に限定し、JS Number/孤立UTF16の内部API coercionは対象外。
入力byte列と再encodeの完全一致は、lossy/BOM変換を受けないcaseだけへ適用する。
借用を返す型でrawbody複製を防ぎ、想定外入力によるslice panicを起こさない。

## ドメイン固有の考慮

UUIDチェックはdomainで行う。codecは既存のwireをそのまま扱う。
fixture採取はNode依存、Rust CLI実行はNode不要。fixture provenanceをテストで照合する。
最初のbinaryは診断用途のみ、Rust版server/既存CLI全体の完成を意味しない。
性能予算は全体design「性能予算 / 比較方法」を適用するが、本codec試験では達成と判定しない。

## エラー処理 / 異常系

短い/未知/不正UTF8等のfixtureを比較し、文字置換とエラーの違いを維持する。
CLI引数/hex/oversizeは2、missing/unreadable fileは1、panic/backtraceで代用しない。
読み込んだbody/不正file内容をエラーログへそのまま出さない。

## テスト / 起動確認

- library integration testは外部JSON fixtureを読み、decode288/encode12ケースの全expected/error/hexを比較する。
  BOM/不正UTF8には明示ケース名を使い、testが単なる自己roundtripにならないようにする。
- CLI integration testはCargoがbuildした実binaryをspawnし、file/hex/IO/hex不正/上限の終了コードとJSONを確認する。
- smokeはrelease binaryを一時worktreeから起動し、外部fixtureのsnapshot値/unknown error/empty stdoutを確認する。
  tempfile/state/PTY/serverは使わず、fixture入力のみ。Nodeも呼ばない。
- fmt --check、clippy --all-targets -- -D warnings、test --workspace、build --release --locked。
- 依存版はCargo.lock、実toolchainと検証結果はtest-result.mdへ記録する。

## 受け入れ基準との対応

- AC1: 入力は固定現行ソースとfixtures/binary-frames.json。integration testでencodeのhexとdecodeのJSONを照合する。
- AC2: 入力はresearch追加採取の境界/UTF8/BOM/固定seedケース。エラー優先順と文字置換を比較し、domain制約を追加しない。
- AC3: 入力は同じfixtureと一時raw file/不正引数。実binaryのstdout/stderr/exit、limit+1読みを検証しNode/serverなしでsmokeする。
- AC4: 入力はCargo workspace、scripts/smoke、docs/compat.mdと実検証コマンド。fmt/clippy/test/release build、隔離smoke、別context reviewを記録する。

## architecture 判定

本workはcodec+薄いCLIのみ。domain/process状態や複雑な依存はなく、上位構造は全体architectureで確定済み。
追加architecture工程は省略し、tasksへ進む。
