# タスク: native JSON値

## 方針 / 順序
root直列。T1で独立core parser/encoder/正負試験、T2でproduction例/資料/親進捗、T3はtest/review/deliverで消化。十file程度なのでsubtask化しない。各task local commit、途中push無し。次consumer切替で旧型を直接削除し、coreを旧moduleへ委譲させない。

## リスク / 留意点
制限はtree生成前に消費し、container size_hintを無条件reserveしない。深さ/nodeの数え方をparse/encodeで揃え、decoded keyのduplicate拒否、standardNumber/UTF8/escape、boundedwriterと部分結果非公開を重要点検。旧UTF16/ECMA/RawJson/ryu-jsが残る範囲は後続として明示し、不在と偽らない。

## テスト方針
native手製Value/JSONのUnicode/標準key/escape/整数/f64と正負、input/output/depth/node/limits exact/over、解析中のNodeLimit優先、typedValue出力境界・error非漏洩。T1重要taskcheck、T2 doc/testはcross。必要時fix-only負対照、scoped clippy/fmt/workspace compiler check、committed外部6入口native smoke、fresh final/修正再review。

## タスク
- [x] T1: native有界parser/encoderを実装する
      対象: protocol/src/json.rs（新規）/lib.rs/Cargo.toml、tests/native_json.rs（新規）、必要なCargo.lock / research A1/A3–A5
      依存: なし
      AC: AC1, AC2, AC3
      点検: 解析中のdepth/node・数値/UTF8/重複・boundedwriterのtaskcheck、native正負試験、local commit
- [ ] T2: native production例と資料を同期する
      対象: protocol/examples/native_json_smoke.rs（新規）/Cargo example宣言、scripts/smoke/.aidev/config.yml、docs/native-json.md（新規）、docs/migration/progress.md、native親tasks、現work証跡 / research A2/A6
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: root旧module依存不在audit、fmt/clippy/workspace/release、cross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver工程）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: native6入口smoke、独立最終review/修正再review、次request/reply/controller切替へ継続
