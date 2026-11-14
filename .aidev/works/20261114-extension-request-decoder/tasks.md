# タスク: 拡張要求decoder

## 方針 / 順序 / 検証
共通JSON borrow/UTF16→拡張header/state→実process/smokeの直列実装。単一sliceとして小規模なのでsubtask化しない。T1/T2はprotocol/state境界のため独立taskcheck後local commit。T3のfixtures/docs中心はcross/最終reviewへ集約してtargeted smoke後local commit。final修正は追加commit、途中pushなし、work完了後も継続する。

- [x] T1: optional protocol/jsonとRawJson/UTF16部品、deep/borrow/escape/境界テスト
      対象: Cargo.toml/Cargo.lock、crates/protocol/Cargo.toml/lib.rs/raw_json.rs、tests/raw_json.rs。research A2/F4/F5。
      依存: なし
      AC: AC2, AC4
      点検: 独立taskcheck（共有parser/Unicode/所有権）、local commit
- [ ] T2: extension request headerとbad-line state、原典oracle照合
      対象: crates/extension-host/Cargo.toml/lib.rs/request.rs、tests/requests.rs、fixtures/extensions/requests.json、現work capture-request.mjs。research A1/A3。
      依存: T1
      AC: AC1, AC3, AC4
      点検: 独立taskcheck（受信validation/state）、local commit
- [ ] T3: Node/nativeの実request fixtureとsmoke、既定/optional境界の文書
      対象: crates/extension-host/src/bin/fixture.rs/examples/request_smoke.rs、Cargo.toml、fixtures/process/requests.mjs、scripts/smoke、.aidev/config.yml、README.md、AGENTS.md、docs/compat.md、docs/migration/progress.md。research A4。
      依存: T2
      AC: AC4
      点検: cross/最終reviewへ集約、local commit
- [ ] T4: workspace checks/build/外部smoke/最終review（test/review工程）
      対象: 現work test-result/review、JSON featureの依存tree、原本hash/HEAD、旧frame/line/process/launch/flowとの回帰。
      依存: T3
      AC: AC4
      点検: 自前製品差分なし、deliver記録commit後次taskへ継続
