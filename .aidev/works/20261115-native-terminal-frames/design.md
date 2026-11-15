# 仕様: native端末binary frame

## 方針 / 対象
現在使う単一wireを新規定義し、JS復号と文字列IDを削除。protocol/src/lib.rs、default binary試験と診断CLIのconsumer、release smoke、資料/config/親T2を更新する。JSONモジュールはこのleafで変更しない。

## 依拠する既存の事実
research A1–A5: lib.rs decode_text/header、CLI input/inspect、tests/oracle.rs/cli.rs/lines.rs、scripts/smoke_frames.py/smoke_lines.py、docs/compat.md。現default CLIは診断用だけでserver接続は無い。uuid1.29.2はworkspaceに存在しserde対応済み（native auth/domain work root確認済み）。

## wire / API
- HEADER_BYTES=20: `[0x53,0x44,VERSION=1,kind,UUIDの16bytes]`。UUIDはnetwork順（Uuid::as_bytes/from_bytes）、非nil。旧文字列形式のfallback/aliasなし。
- kind OUTPUT=1、SNAPSHOT=2、INPUT=3。output/inputは残りを任意bytesとして借用。
- snapshotはheaderに続くcols:u16LE/rows:u16LE、その後はUTF8 text。cols/rowsは非zero、UTF8はstrictでBOMを文字として保持。
- MAX_FRAME_BYTES=4MiB、header/bodyを含む。encode時は追加前の長さを確認、decode時は解釈前に総量を確認する。
- `Frame<'a>`のpane_idはUuid、output/input bodyとsnapshot textは借用。`encode_output_frame(Uuid,&[u8])` / `encode_input_frame(Uuid,&[u8])` / `encode_snapshot_frame(Uuid,u16,u16,&str)`はResult<Vec<u8>,EncodeError>。
- DecodeErrorはLimitExceeded/TruncatedHeader/InvalidMagic/UnsupportedVersion/UnknownType/InvalidPaneId/TruncatedSnapshotHeader/InvalidDimensions/InvalidUtf8。EncodeErrorはLimitExceeded/InvalidPaneId/InvalidDimensions。固定messageのみ、入力値を出さない。
- decode優先順は容量→header長→magic→version→type→UUID→各body。raw bodyは解釈せず、snapshotだけ寸法/UTF8を検証。

## CLI / smoke
`sodactl debug frame-inspect|line-inspect --file|--hex`へ直接変更し旧compat名は受理しない。frame成功JSONはversion/type/paneIdとbody、エラーnameはFrameError、IO1/引数とcodec2/成功0を維持。開発診断入力16MiBは共有上限、frame自体は4MiBで拒否。lineの実装は後続で整理し、現leafでは呼出し名とnative通常行の診断試験だけを更新。

protocol旧oracle試験をnative roundtrip/全header切詰め/不正magic/version/type/UUID/UTF8/寸法/容量/borrowing/BOM/生bytes試験へ直接置換。CLI fixture比較をnative typed encoderから作ったfile/hex正負試験へ置換。line CLI試験も通常入力の正負へ整理し旧oracle読取を外す。smoke_frames.pyはPython stdlibだけでcurrent header/bodyを組み立てfile/hex/不正を確認する。外部旧fixtureを読まず、scripts/smoke --frames（既定も同じnative入口）を現行configへ追加する。

共通旧fixture/索引群は親T3で削除するまで未使用の履歴資料として残し、現行test/smokeやruntimeから参照しない。docs/compat.md先頭を履歴扱いへ明確化してdocs/terminal-frames.mdへ誘導。完全なCLI/WS/Vueは後続feature work。

## エラー / 所有 / 検証
codecはI/O/起動/認可を行わない。nilの除外は境界で、IDの実在・操作権限は後続server。有限の入力だけを借用/encodeし、エラーにraw入力を含めない。固定byte単体入力と手製UUID/Unicode/invalidをtestsへ作り、原典完全一致は条件にしない。

## AC対応
- AC1: 手製UUID/全byteパターン/Unicode+BOM/寸法のnative encode/decodeとborrow pointer試験。
- AC2: 各header prefixとmutations、snapshot UTF8/zero寸法、容量のexact/over、nil encode/decodeの正負。旧decode_text不在audit。
- AC3: native encoderのfile/hexをCLI実行、invalidhex/usage/IO/frame失敗の分類。line通常入力とdebug名、旧alias不受理を確認。
- AC4: scoped/native tests/clippy/fmt/workspace check、committed外部auth/domain/frame release smoke、重要taskcheck/cross/fresh final/task commit。親T2は部分進捗として次JSON/extensionへ。

## 構造評価
単一codecと既存診断consumerの型変更で、新規runtime component/複雑な所有は無いためarchitecture工程は追加しない。
