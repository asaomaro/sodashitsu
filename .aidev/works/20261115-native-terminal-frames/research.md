# 調査: native binary frames

## root一次確認 / アンカー
- A1: protocol/src/lib.rs decode_text/decode_frame/header/encode_*。任意str IDをu8 lengthで持ち、BOM除去/不正UTF8置換を行い、library容量/UUID/寸法検証はない。raw body借用は通常機能として維持可能。
- A2: rgで全Rustconsumerはprotocol/tests/oracle.rs、sodactl/src/main.rs、sodactl/tests/cli.rsだけ。server/PTY/Vueはまだ結線されていない。原子的に型/APIを置換できる。
- A3: CLIはcompat frame-inspect/line-inspect、16MiB file/hex入力・IO/引数分類を提供。tests/lines.rsとscripts/smoke_lines.pyもcompat名を呼ぶ。別aliasを残さずdebugへ同期可能。
- A4: scripts/smoke_frames.pyとprotocol/CLI試験はfixtures/binary-frames.jsonの旧TextDecoder一致に依存する。fixtures/contracts/manifest.json/inventory.jsonとtools/compat/entries.mjs/check.pyも旧fixtureを索引参照するが、プロジェクトsmokeから既に旧contracts入口は除外済み。共通旧索引/fixture撤去は親T3へ集約し、現leafのnative試験は参照しない。
- A5: docs/compat.md先頭binary節は旧契約資料で、後ろには未整理のhost資料が続く。先頭をnative-frame資料へのリンクと履歴扱いへ変更し、CLI例の名前も同期する。新current docsはdocs/terminal-frames.md。

## 設計へ
単一native headerはmagic/version/typeと固定16byte UUID、借用raw body/strict UTF8 snapshot。magicは自己識別用で旧形式判別をしない。frame総量4MiB/非nilUUID/正のu16寸法を境界検証する。エラーは固定enum、入力を含めない。

JSON/UTF16/ECMA/host line BOM等は後続leaf、共通旧oracle資料は親T3。旧frame受理や新旧形式の切替を作らない。新形式を後続Vueクライアントへ直接実装する。
