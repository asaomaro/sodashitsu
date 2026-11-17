# タスク: PJファイルのprimitiveとCore

## 方針 / scope
AC入力元は親../requirements.md「完了条件」「相互作用の受け入れ基準」、仕様は../design.mdのFS/値/資源/異常系、境界は../architecture.mdの01-core。親tasksが固定したpersist局所拡張＋purecurrent DTO/Context FSだけを担当し、actual認証/Source/Broker/HTTP/Vueを実装しない。rootが実装/一次照合し、重要taskcheck/cross/fresh final、task local commit、途中push/子deliver無し。完了後02-runtimeへ進む。

## 作業順序 / リスク
T1のpolicy/descriptor一覧/nlink、T2の元mode保持、T3のstrict DTO/limits、T4のContext FSへ進む。private defaultや既存atomic commit/effect/cleanupを緩めない。新unsafe/OS sandbox/完全CAS保証を作らない。pure ticketは認可にならず、last current predicateと実actorは02が責任を持つ。

## テスト方針
current private UID/mode/defaultが維持され、group writableな明示project policyだけが許容されることを実FSで確認。sameFD names/openat/no symlink/links、literalpath/bounds/serde、stable read/invalid UTF8/NUL/512KiB/empty、search limits/softcutoff/skip、read metadata/hash/元mode/競合/actual rename/cleanup/effect/predicate orderを実Contextで確認。重要guard一箇所変異→actual build/named FAILED→exact source/SHA復元、変異中の別edit/build/review無し。private fixtureだけ、元repo/固定参照/実state/稼働server/credentials不変更。既存関連persist/artifact/taskの回帰をscope別uniqueで数え、無関係suiteを重複実行しない。

## タスク
- [x] T1: persistへ明示project directory policy・同descriptor一覧/metadata・nlinkを追加する
  対象: research A1/追補、architecture persist、crates/persist/src/file.rs::Metadata/ParentDir/ReadPolicy、必要なら新file/directory.rs、既存tests/compile-fail
  依存: なし
  AC: AC2, AC3, AC5, AC7
  検証: private owner/forbidden022不変、明示policy継承/current再検査、trusted`.`openat→safe OwnedFd/Dir、件数/byte/deadline/UTF8名、NOFOLLOW entry metadataとregular links。IOと安全なのでtaskcheck対象。
- [x] T2: private defaultを保ち元file modeを指定できるatomic prepareを追加する
  対象: research A2/A3、architecture PreparedWrite、crates/persist/src/atomic.rs::PreparedWrite::prepare/commit_with_check
  依存: T1
  AC: AC2, AC4, AC5, AC7
  検証: 既存prepare0600、新明示mode0777、invalid特殊bit拒否、実renameで0755維持、parent非chmod、effect/cleanup/current predicate/Context所有を不変更。保存なのでtaskcheck対象。
- [x] T3: workspace-files crateへstrictcurrent DTO/path/version/status/limitsを定義する
  対象: research A7、architecture Core、crates/workspace-files/src/lib.rs/values.rs/requests.rs/status.rs/limits.rs（新）、root Cargo.toml/lockと既存protocol boundedJSON
  依存: なし
  AC: AC2, AC3, AC4, AC5, AC7
  検証: 6API request/response/knownID、unknownkey/UUID/管理領域/relativepath/empty root/query/mode/state/effect/cleanup/null/byte budgets、ReadTicket非Deserialize/非認可。protocolなのでtaskcheck対象。
- [x] T4: Context内のpinned PJ read/list/searchとticket保存処理を実装する
  対象: research A1/A2/A3/A7、architecture Core project/read/list/search/write、T1/T2/T3の型とContext、crates/workspace-files/src/*/tests（新）
  依存: T1, T2, T3
  AC: AC2, AC3, AC4, AC5, AC7
  検証: 実parent chain/identity/links/root交換/管理path/特殊file/UTF8/NUL/512KiB、有限一覧/検索/soft partial/current最終検査、読込metadata/hash照合→private temp→最終検査→current predicate→rename/effect・元mode、writer race限界。actual grant/保存journal/owned scheduler/UIは02/03/親の未結合へ明記。保存/安全/所有なのでtaskcheck対象。
