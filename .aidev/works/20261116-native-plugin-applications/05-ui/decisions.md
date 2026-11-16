# 決定記録

## D1: current Vue consumerを八つの直列taskへ分解する
- 背景: 親の05境界はAppClient/accepted owner、main/追加ViewHost、selector/project/dialog/focusと親の実SDK結合入口。01〜04は独立review済み。
- 決定: current値/API、catalog所有、accepted操作所有、単独表示、選択確認dialog、App全結線、親試験入口、正式確認の順に進む。単層の既存子を再分割しない。T1〜T6は状態/protocol/所有/focusに関わる重要taskcheck、T7のテスト入口/文書だけはcrossへまとめる。T8はtest/reviewで消化する。
- 理由 / 代替案: backendのcurrent DTO、実ConnectionGrant、既存DisplayClient/FrameHost/DisplayFocusへ直接接続し、別台帳/ダミーgrant/旧readerを作らない。root実装/一次照合、重要taskcheck/cross/fresh final/修正再review、各task local commit、途中push無し。
- 影響: 子は単独Vue契約と既存browser回帰、親が実SDK/native Authority/API/CLI/servedVue全結合/全恒久smokeを受入。上位native全移行の未完scopeを維持。

## D2: T1はcurrent API値と実Clientの接続/本文所有を直結する
- 背景: generic protocol.parseJSONはouter duplicate keyを検出せず、display-frameのexact JSON checkerは64KiB/d8/n4096固定。catalog512KiBと既知結果/構成の現在型には別budgetが必要。
- 決定: apps.tsで現在のcatalog/宣言/instance/7構成variant/operation/PublicOperationsをstrict検査し、有限標準JSON grammar/decoded duplicate/UTF8/byte/depth/node検査を行う。公開操作paramsはraw入力を検証後そのままJSON object位置へ埋め込み、u64をNumberへ変換して再serializeしない。schema/result_jsonも元の文字列を保つ。
- 理由 / 代替案: backendのcurrent値を直接consumeし、旧reader/仮grant/Entry永続shadowを作らない。Clientは実welcomeから保持したconnectionをUI構成のread/change/knownだけへ付け、semanticはsessionのみ。epoch/current ID、単一JSON content-type/expected status/宣言・累積本文上限とcancelを確認する。generic HTTPの拒否bodyもcancelして所有を閉じる。
- 影響: apps9＋Client61=70selected unique（new15含む）、typecheck pass、7single-policy negativeの実Vitest transform/指定FAIL・AssertionError/bytes SHA exact復元→再70pass。HTTP/client fixtureはtransport契約でありreal server grantの受入と呼ばない。初回TS narrowing/targets型のcompile rawを保持して修正。追加探索2: 既存Client試験の実ファイル/fixture確認、producer実保存結果/Outcomeのアンカー補完。単独表示/owner/UI/実served結合は後続/親。

## D3: T2は一つのactual readを取り消した後もsettlementまで所有する
- 背景: visible/current catalogが必要だが、workspace/接続/Source変更時のreadを放棄して新しいreadを重ねると取得数/本文所有が上限を外れ、古い宣言で確認できてしまう。
- 決定: AppClientはcurrent catalog一つとread一つ、revision/実Client generation/workspace/visibleのstampを所有する。開始時刻はmonotonic clockで記録し、refresh/reconnect/切替でも実read開始2秒間隔を縮めない。取り消したreadはsettlementまで保持してから次へ進み、get時も実phase/generationを照合する。hidden/disposeにidle timerを残さず、disposeは全readをjoinする。
- 理由 / 代替案: body/宣言を別永続台帳へ複製せず、公開getterの現在値はtyped copyとして渡す。実host epoch内のrevision後退/別workspaceを拒否し、診断は固定reasonだけ。失効した結果は型clone前に捨てる。時計注入/transportは単独試験用契約で、productionは実Clientとperformance.nowを使う。
- 影響: fake clock/late transport契約8unique pass、5single-policy negativeの実Vitest transform/指定FAIL・AssertionError/exact SHA復元→再8pass、typecheck pass。追加探索0（累計2）。実visible条件とSourceのinvalidate呼出はT6、実HTTP/bodyの全結合は親へ残す。
