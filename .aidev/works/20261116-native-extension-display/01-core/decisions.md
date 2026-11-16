# 決定記録

## D1: 親producer境界を継承し、正式確認をtest/reviewで消化する
- 背景: 親の全13ACと4子境界/直列依存が確定している。01-coreは現在wire/modelとhostの弱い/同期接点だけを提供する。
- 決定: T1〜T5を重要taskcheck後に各local commit、T6はtest/reviewで消化しcoding承認時は未チェックでよい。実server/SDK/screen/rendererの結合はこの子で受入しない。
- 理由/影響: root実装/一次照合・別context doccheck/taskcheck/cross/fresh finalを維持し、mockの単独契約を実機能と偽らない。review後は02へ自動前進し、途中push/PRをしない。

## D2: T1のJSON型を標準値として保持しbrowser境界を明示する
- 背景: T1のDataはi64/u64を正確に保持する。追加のconsumer照合が必要になり、rootがNode SDK json.mjs（Node専用util/Bufferを使う）とVue protocol.tsを直読した（unplanned lookup 1）。既存Vueのsafe-integer検査を緩めるとPTY/metadataにも影響する。
- 決定: coreは正確な標準JSONを維持し、consumer send envelopeはdata_json文字列とする。frameで標準JSON.parseのreviver sourceを使ってunsafe integer lexemeをBigIntへ復元する。floatはNumber、未対応はunsupportedであり精度を落とすfallbackを作らない。
- 根拠/影響: rootが[ECMAScript InternalizeJSONProperty](https://tc39.es/ecma262/multipage/structured-data.html#sec-internalizejsonproperty)のsource生成とreviver第3引数を直読し、Chromium153でu64::MAX/i64::MIN/f64/-0の小試作を確認した。designへencoded envelope予算と表現を明記、実結合は02〜04/親で検証する。JS quirk互換や旧readerは導入しない。workspace dependencyはhostが実際に使うT5で追加し、T1では未使用の警告を残さない。
