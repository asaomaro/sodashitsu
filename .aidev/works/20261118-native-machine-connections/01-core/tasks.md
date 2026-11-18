# タスク: machine純粋core

## 実装方針
親T1のscopeを継承する。native profile/catalog/operation DTOとwire/control/flowを実装し、host注入のUUID/時刻/entropyを使う。OS/auth/保存IO/SSH/実providerの代用品を作らない。root実装、重要task別独立taskcheckとlocal commit、最後cross/fresh final。

## 順序 / リスク / テスト方針
下の依存に従う。public constructor/decoder両方でstrict invariantsを守る。JSONは既存protocolのduplicate拒否bounded parserを使う。sequence/credit/queue/close状態は不正入力時に部分更新しない。秘密型はDebug/Serializeを実装せず、token wire出力のみ明示経路。protocolと有限状態の正負、実guard変異/build/指定FAILED/exact復元を記録する。pure sliceの恒久smoke/committed外部targetで検証し、actual SSH/二server/全15ACの共同受入は親T6へ残す。

## タスク
- [x] T1: native profile/catalogとoperation入力のstrict codecを実装する
  対象: research A1、parent design registry/API、Cargo.toml/lock、crates/machines/{Cargo.toml,src/lib.rs,src/limits.rs,src/codec.rs,src/profile.rs,src/registry.rs,src/operations.rs}（新）、参照 crates/protocol/src/json.rs
  依存: なし
  AC: AC1, AC4, AC6, AC8, AC9
  点検: taskcheck必須（公開schema/UUID/target/予算）。
  検証: native JSON duplicate/unknown/version/限界、UUID canonical/nil/distinct/collision、target注入/IPv6/port、UTF8 remote absolute path/label、厳密change/runtime/ref、bytes/node/depth、private fields/constructor保持。
- [x] T2: 36byte frameとstrict control/秘密token codecを実装する
  対象: research A1、parent architecture strict wire表、crates/machines/src/{wire,control,token}.rs（新）、limits/codec/lib
  依存: T1
  AC: AC2, AC4, AC6, AC8, AC9
  点検: taskcheck必須（protocol/seq/秘密/有限allocation）。
  検証: 全kind/control exact shapes/role/enum/capability、partial header/payload/EOF/不正len/seq/reserved/nil、bootstrap Connect/Attach置換、bytes/JSON depth-node/duplicate、token canonical/raw明示出力/非Debug。
- [x] T3: bounded channel/credit/half-close/closeとknown operation状態を実装する
  対象: research A1、parent architecture flow/catalog不可逆境界、crates/machines/src/{flow,operations}.rsとoperations/book.rs、limits/lib
  依存: T1, T2
  AC: AC1, AC4, AC6, AC8, AC9
  点検: taskcheck必須（所有/状態/credit/close）。
  検証: actual consume分のみcredit/累計/二重返却/overflow、未open/unknown ID、fair有限queue/close purge/actual settlement前entry保持、片側EOF後response、同owner/runtime/id dedup/conflict/期限/oldboot/record予算/known save effectと取消の境界。authの現在性やactual完了はhostから実照合し、この子のbooleanでgrantを発行しない。
- [ ] T4: Core恒久smoke/外部target検証と公開境界の文書を整える
  対象: research A7、scripts/smoke/.aidev/config.yml、crates/machines/tests（新）、子test-result/review、parent契約索引
  依存: T1, T2, T3
  AC: AC1, AC2, AC4, AC6, AC8, AC9
  点検: docs/test/smokeだけのため単独taskcheck無し、cross/fresh finalで点検。
  検証: scoped cargo fmt/check/testと全guard陰性/復元はcoding、committed外部worktree独立target smoke/strict coverage/verifyはtest工程で消化する（D6）。親接続未結線/OS未受入を明示する。
