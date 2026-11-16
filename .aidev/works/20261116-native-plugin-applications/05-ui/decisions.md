# 決定記録

## D1: current Vue consumerを八つの直列taskへ分解する
- 背景: 親の05境界はAppClient/accepted owner、main/追加ViewHost、selector/project/dialog/focusと親の実SDK結合入口。01〜04は独立review済み。
- 決定: current値/API、catalog所有、accepted操作所有、単独表示、選択確認dialog、App全結線、親試験入口、正式確認の順に進む。単層の既存子を再分割しない。T1〜T6は状態/protocol/所有/focusに関わる重要taskcheck、T7のテスト入口/文書だけはcrossへまとめる。T8はtest/reviewで消化する。
- 理由 / 代替案: backendのcurrent DTO、実ConnectionGrant、既存DisplayClient/FrameHost/DisplayFocusへ直接接続し、別台帳/ダミーgrant/旧readerを作らない。root実装/一次照合、重要taskcheck/cross/fresh final/修正再review、各task local commit、途中push無し。
- 影響: 子は単独Vue契約と既存browser回帰、親が実SDK/native Authority/API/CLI/servedVue全結合/全恒久smokeを受入。上位native全移行の未完scopeを維持。
