# タスク: 現在拡張パッケージの作成/検査

## 実装方針 / split判定
約18–23product filesで一つの可搬package作成/検査を実装する。manifest/bind→container→owned IO→CLI/恒久smokeの4実装taskを順にlocal commit。single tasks.mdと段階commitで扱い、subtask化しない。独立に着地できるinstall/台帳/有効化/削除は次workへ分け、親T7は未完了。root実装/一次照合、独立contextは点検だけ。

## リスク / 留意点
global JSON最大8MiBを増やさない。header128KiB/manifest64KiB/container32MiB/file8MiB/128filesとchecked offset、raw payloadの非複製、pathのportable/casefold/prefix衝突、現在Entry bindのdisabled/scope/targetを守る。FD stable readと全tree snapshotを混同しない。CreateOnly/cleanup/settlementを所有し、観測timeoutやsignalで実IO/公開済みeffectを捨てない。任意code/hook/依存解決・旧reader無し。

## テスト / 点検方針
T1–T4は公開契約/形式/IO/取消所有の重要taskcheck。各taskの追加docs/testsだけの点検はcrossへ集約し、全体crossとfresh finalを省かない。修正は単一保護のactual build負対照→生出力→元bytes/SHA厳密復元→rebuild正対照/再点検、負対照中に他edit/build/reviewerを重ねない。private Temp/明示fixtureだけで純粋契約・実IO/CLI・現在Rust/Node payloadを試験する。恒久21本目を追加し、committed外部worktree/別targetの全21smokeを正式testへ。source不変の全体test/UI unitを理由なく二重実行しない。

## チェックリスト
- [x] T1: package crateと現在manifest/Entry bindを実装する
  対象: research A1/A2、architecture pure境界、新crates/extension-package/Cargo.toml・src/lib.rs/error.rs/manifest.rs・tests/manifest.rs、workspace Cargo.toml/Cargo.lock
  依存: なし
  AC: AC1, AC2, AC3, AC6
  点検: 重要taskcheck。単一schema/strict JSON/版/portable path/casefold/prefix/limit、native targetとJS、Entry bindの絶対化/disabled/権限・View/args/target不一致を検証。未実装のcontainer/IO/CLI stubを公開しない。
- [x] T2: binary container/借用Package/有界Builderを実装する
  対象: research A2、architecture payload owner、新crates/extension-package/src/bundle.rs・tests/bundle.rs、src/lib.rs/error.rs
  依存: T1
  AC: AC1, AC2, AC3, AC6
  点検: 重要taskcheck。magic/未知版・header JSON・record順/個数/path/hash、rawbinary/空file/切断/余剰/over/checkedoffset、32MiB全体・8MiB/file・128files、Builder poison/不足/一つのpayload Vecと借用解析/metadata非payloadを確認。
- [x] T3: source読取と新規出力・検査のIO所有を実装する
  対象: research A3/A4、architecture Store/FD/worker、crates/extension-package/src/io.rs・tests/io.rs（新規）/lib.rs/Cargo.toml、bundle.rs::hashのcrate内visibility、既存persist API参照
  依存: T1, T2
  AC: AC2, AC3, AC4, AC5, AC6
  点検: 重要taskcheck。root/子NOFOLLOWとidentity・権限・regular・stable/file/総量、宣言外非読取、実CreateOnly衝突・cleanup・private保留でcancel/deadline/commit・effect/settlement/FD解放を確認。既存persistを書き換えず製品env失敗注入無し。
- [x] T4: plugin pack/inspect CLIと作者手順・恒久smokeを結線する
  対象: research A5/A6、architecture plugin driver、新crates/sodactl/src/plugin.rs・tests/plugin.rs、main.rs/Cargo.toml、scripts/smoke_package_format.py（新規）/smoke/.aidev/config.yml、docs/extension-packages.md（新規）とSDK/host手順
  依存: T1, T2, T3
  AC: AC1, AC2, AC4, AC5, AC6, AC7
  点検: 重要taskcheck（signal/operation/公開API）。実CLI/minimalenv/privateHOMEの作成→検査・JSON/exit・衝突/壊れた入力、cancel/signal/期限後もpending/settlementとeffectを保持、signal setup失敗前非受付を検証。Rust release SDK/Node例をdataとして扱い、登録/コード実行無し。既存20smoke維持して--package-formatを21本目へ追加。
- [ ] T5: 正式test/fresh final/local deliverと親同期を行う（test/review/deliver工程で消化）
  対象: T1–T4全成果物、work test-result/review/walkthrough/verifyと外部driver、docs/migration/progress.md・親T7
  依存: T4
  AC: AC6, AC7
  点検: 実装差分を作らない工程実行task。coding承認ではD3により未チェック/tasks_done4、全cross/committed外部21smoke・必要scoped検証・fresh final/修正再点検後にチェックしてverify strict/local deliver。直ちに導入/台帳/有効化/削除と業務servicesへ継続、途中push/PR無し。
