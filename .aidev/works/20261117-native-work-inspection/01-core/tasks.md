# タスク: readonly work inspection Core

## 実装方針
scopeは親 [tasks.md](../tasks.md) T1、仕様は親 [design.md](../design.md)「Sourceと探索規則」「Metadata」「インターフェース / データ構造」「所有・状態遷移」、構造は親 [architecture.md](../architecture.md) Core各module。AC正典は親 [requirements.md](../requirements.md)「完了条件」。research A1/A2/A7は親 [research.md](../research.md) の実装アンカー。actual runtime/認証/HTTP/Vueを実装せず、非Deserialize catalogue/Context FSをproducerにする。再split無し。

## 作業順序と依存関係
下の依存に従う。protocol/parserを先に検証し、source discovery/capture、そのtrusted recordのselected readへ進む。Core単独のunit/private FSだけを子で検証し、actual caller/HTTP/served DOMは親へ残す。

## リスク / 留意点
CLI enabled状態を推測せずmetadataを実行しない。public files.read/書込quota無し。configured rootとchild linkを区別し、固定source外を読まない。global資料でもPJ identityを前後で確認する。YAML unknown fieldにもbudgetを掛け自由診断を露出しない。本文/FDを長期保持しない。root実装/一次source、重要taskcheckとcross/fresh final/修正再review、taskごとlocal commit、途中push/子deliver無し。

## テスト方針
strict JSON/type/UUID/ID重複/shape/byte/depth、YAML型/duplicate/tag/alias/unknown depth/default/limits、private PJ/HOME/engine/admin実FSのroots/規約/同名/dedupe/partial/link/special/UTF8/上限、current metadata/version/root/PJ/priority guardsを検証する。重要guardは一箇所変異→actual build/named FAILED→exact bytes/SHA復元、生出力保持。変異中に別edit/build/reviewを行わない。実state/HOME/稼働PTY/元repo/固定参照は不変更。

## タスク
- [x] T1: strict current DTO/limitsとbounded YAML metadataを定義する
  対象: research A1,A7/F8,F9、architecture codec/contract/metadata、crates/work-inspection/src/{lib,limits,codec,contract,metadata}.rs（新）、Cargo.toml/lock、workspace-files validated values
  依存: なし
  AC: AC2, AC3, AC4, AC5, AC7
  検証: exact fields/null/enum/UUID/source role/ancestor/count/ID uniqueness/hash、unknown/duplicate/deep/large JSON、typed YAML/default/duplicate/tag/alias/unknown depth/Unicode limits/no snippets。protocolとparserなのでtaskcheck対象。
- [x] T2: 固定source/規約/有限catalogueと実FS metadata収集を実装する
  対象: research A1,A2,A7、architecture sources/catalogue、crates/work-inspection/src/{sources,catalogue}.rs（新）、workspace-files::project/read/list、persist::ParentDir
  依存: T1
  AC: AC2, AC3, AC4, AC5, AC7
  検証: fixed roots/nearest Git/祖先16/source64/visits2000/depth4/items256/rules64/retained bytes、Claude/Codex規約、same physical dedupe/同名併存、partial diagnostics、configured symlink/child拒否、noexec、actual PJ/root再検査。FS/保持/安全なのでtaskcheck対象。
- [x] T3: 選択した本体/資料のreadonly再検査と非認可ticketを実装する
  対象: research A1,A2,A7、architecture read/Catalogue、crates/work-inspection/src/read.rsと専用tests（新）、workspace-files::ReadTicket/Context
  依存: T2
  AC: AC2, AC3, AC4, AC5, AC7
  検証: listed UUIDのみ、relative resource境界、singlelink/UTF8/NUL/byte、SKILL metadata/hash/source/PJ/priority変更、global資料でもPJ交換拒否、soft partialとhard cancel/timeout区別。FS/安全/protocolなのでtaskcheck対象。
