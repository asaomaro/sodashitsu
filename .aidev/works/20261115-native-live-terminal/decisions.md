# 決定記録

## D1: 累計journalをliveへ接続しない
- 背景: current Sessionは有限診断/checkpoint用、長時間shellは累計予算超過となる。
- 決定: 継続用native端末入口を実装し、同じkernel/parser/eventを共有する。旧Node/PTY引継ぎの未使用宣言は削除する。
- 理由: 通常の継続利用と有限診断は異なる予算。旧reader/fallbackや上限撤去で診断の保証を弱めない。
- 影響: 本leafで実PTY結合を実証後、次sliceでHTTP/domain mutationとlive serverへ直接結線。親T5は本leafだけで完了にしない。

## D2: private Session storageを共有しliveだけ非journal helperを使う
- 決定: LiveConfig/LiveSessionを追加しkernel/parser/Viewを共用、Deref/checkpointは公開しない。rawbyte解析、owner-driven同期期限、combining64上限を採用。
- 理由: 二重kernelを作らず、finite診断の累計予算を弱めない。無限combining保持は継続利用で許容できない。
- 影響: owned Event::ResourceLimitとPoisonedを結線、Cellサイズ/COWは維持。正式性能の達成主張なし。
