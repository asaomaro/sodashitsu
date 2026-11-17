# タスク: actual PJファイルサービス / 保存と終了所有

## 方針 / scope
AC入力元は親../requirements.md「完了条件」「相互作用の受け入れ基準」、current仕様は../design.mdのAPI/権限・scope/資源/FS/異常系、責務は../architecture.mdの02-runtime。review済み01-coreのpure producerへactual認証/Source PJepoch/有限scope・document journal/owned scheduler/HTTP/起動終了を結ぶ。scopeを再決定せず、served Vue/keyboard/focusは03/親へ残す。rootが実装/一次照合、重要taskcheck/cross/fresh final、task local commit、途中push/子deliver無し。

## 作業順序 / リスク
T1でprivate共通CallerGrantと同publication PJ epoch、T2でactual scope/読込ticketとfinite readonly owner、T3でticket一回保存/current predicate/actual outcome・lease・shutdown、T4で実auth/body限界/strict HTTP、T5で起動終了の全結線・恒久smoke/docsを進める。private既定・既存app/instanceepoch/認可意味を維持する。SourceBusyを失効と混同せず、statusは旧scopeの同owner結果だけを読める。Context cleanup errorはouter OutcomeにもmergeされるのでCore結果だけを見ない。guard内IO/await/通知/最後FD・大textdrop無し、全受理jobとblocking closureがnamespace lifetimeを持つ。

## 検証方針
actual AuthService/Clients/current Source/StateFilesをprivate HOME/state/PJ/portで使う。fake credential/GUI grantで認可を作らない（session APIなので架空GUI grantは不要）。same owner/別session/無認証、PJ変更/解除/往復・root置換/無関係focus、finite scope/document/queue/active/write lane、readonly5秒/soft partial/write precommit10秒、lost receipt/current commit/保存effect/cleanup/unknown/stop/実joinをbarrierで確認。server child環境だけを隔離し全process.envを書換えない。実model/実credentials/元repo/固定参照/稼働serverは不変更。
重要guard一箇所変異→actual rebuild/named FAILED→exact byte/SHA復元、変異中に別edit/build/review無し。関連app/task/artifact/private保存の回帰と全consumer静的検査、new files恒久smokeとcommitted外部target、unique重複除外。実browserの未結合穴は03/親へ明記する。

## タスク
- [x] T1: actual CallerGrantをprivate共通化しSourceへPJ-only epochを追加する
  対象: research A4/A5とroot追補、architecture caller/Source、runtime/apps/grants.rs→runtime/caller.rs、実consumer import、runtime/mod.rs、panes/source.rs/new source/workspaces.rs、既存Source/actual session tests
  依存: なし
  AC: AC1, AC5, AC7
  検証: actual session/Clients/current auth/revocation/同session関係は同じ、既存app policyを維持。PJ変更/解除/削除・復活/ABAでepoch進行、focus/layout/他workspaceは不変、document/epochは同publication、busy/current guard。権限/状態なのでtaskcheck対象。
- [x] T2: actual scope/読込ticketと有限readonly IO ownerを実装する
  対象: research A3/A4/A5/A7、architecture Broker/owner、runtime/files/mod.rs/scope.rs/records.rs/owner.rs（新）、Core ProjectSpec/ReadTicket/list/read/search/limits、StateFiles/Clients接点
  依存: T1
  AC: AC1, AC2, AC3, AC5, AC7
  検証: 実caller/current PJ→owned root検査→再認可後scope、同owner/epoch/identity scope再利用、8/64scope・32/128docs・TTL、queue8/active2、受付から5秒/soft partial/504、late read/失効/busy/no wrongscope、accepted readonly actual joinとStateFiles lease。HTTP公開/作用writeは後続。所有/権限/状態なのでtaskcheck対象。
- [x] T3: known document一回保存/current commit/結果追跡とshutdownを実装する
  対象: research A3/A7、architecture Files journal/owned worker、runtime/files/write.rs/records.rs/owner.rs（新）、Core.save/Context monitor/StateFiles、runtime/transport.rs shutdown
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: idle known ticketだけ一度queueへ/予約失敗非消費、duplicate/lost reply/unknown/不在から再作成無し、同時write1、old metadata/hash/actual effect・cleanup/outer error、最終current predicateとprecommit期限、commit後失効でもsettle、scope失効後の同owner status、queued/active/actual closureのstop/lease/IO回収。保存/所有/権限なのでtaskcheck対象。
- [x] T4: current authenticated HTTPの6endpointとbounded body/strict結果を接続する
  対象: research A5、architecture HTTP、runtime/http.rs/router/middleware、new http/files.rs、Core DTO/limits、実HTTP/TLS session fixture
  依存: T3
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: 無認証の巨大bodyは前段で拒否、actual token/session cookie/revoke、exact6 shapes/map/string/mandatory nullable/knownID、16KiB/3MiB+16KiB・decoded512KiB、固定error/status/redaction、scope/read/list/search/save/statusを実FSへ結線しTTL/lost observer/restartで再送無し。public protocolなのでtaskcheck対象。
- [x] T5: runtime起動終了と恒久files smoke/関連回帰・文書を整える
  対象: research A5/A6、architecture startup/shutdown/test、runtime/mod.rs/transport.rs/Shared、scripts/smoke/.aidev/config.yml、docs workspace files/API/進捗（新または追記）、private actual server process fixture
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: real binaryで起動/認証→actual FSと保存→status→通常restart旧ticket無作用/stop、既存app/artifact/task/PTY/private state不変、committed外部target files/server恒久smoke、未結合served UIと上位残の明記。起動終了productに触れるのでtaskcheck対象、docs/test部分はcrossにも集約する。

T5実績注: D1/D6のとおり起動終了productはT4で点検済み。T5差分は恒久smoke/config/利用文書と既存panes fixture修正だけなので、AGENTSに従って単独taskcheckを追加せずcrossで点検する。外部committed smokeはtest工程で実施し、受理はその結果後。
