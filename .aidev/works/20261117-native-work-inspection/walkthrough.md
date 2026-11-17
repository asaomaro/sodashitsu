# レビューガイド: current PJの規約・スキル参照

## 変更概要 / 目的
現在の実認証・明示PJへ規約とスキル候補を結び付け、参照してから作業を依頼できるようにした。固定sourceのbounded Core、actual caller/PJ/IO owner、current Vue consumerを3子に分けて受入。候補からCLIの有効化・実行許可を推測せず、script/import/commandを実行しない。

## 結合の重要ポイント
- `crates/work-inspection`: metadata/ticketだけの非Deserialize catalogue。固定source/root/親chain/PJ実体とrule priorityをread前後で確認。global資料でもPJ identityを再検査する。
- `runtime/files/inspection.rs` → `runtime/work`: actual session/同runtime/current PJ epochを再利用し、Source→files records→work recordsの小さい採用guardへ接続。readを公開write Documentへ登録しない。
- `runtime/work/{mod,records,owner}.rs`: active1/queue4、有限cache/TTL/owner。inactive rowもactual refsが終わるまで課金。observer取消・期限を実settlementと混同せずStateFiles leaseを保持。large DTO/drop/IO/awaitはSource guard外。
- `runtime/http/work.rs` / `Shared` / `transport`: actual認証をbody収集前に行い、strict current POST/有限JSON/固定errorを適用。workを必須生成し、実IO終了を待つ。外部faultと自身のworker故障を区別する（D9）。
- `web/src/work-inspection.ts` / `work-client.ts` / `client.ts`: actual bytes/hash・ID/kind/path/epochを検査し、one actual promiseとlatest intentだけを保持。UI modelは権限ではない。
- `App.vue` / `WorkInspection.vue`: 各publicationをcoalescing前に反映。PJ往復/切断/失効/期限はstale/manual refresh。native dialog/plain text、open/close以外のfocus非奪取、IME/clipboard/PTY境界を守る。

## 処理フロー
```mermaid
flowchart LR
  UI[明示操作] --> H[actual session HTTP]
  H --> B[current PJ binding / finite owner]
  B --> C[Core bounded FS / metadata / ticket]
  C --> S[actual settlement / final current guard]
  S --> V[hash / correlation / latest intent]
  V --> UI
```

## 親の追加確認
`web/tests/work-inspection-family.spec.ts`の2件が、global readとlogical Source不変のphysical PJ差替え、および明示missing engine root/優先規約の後出現をactual FS→service→served Vueで確認。旧read拒否→manual refresh→実本文となること、UUID/Source revision/PTY runを不必要に変えないことを確認した。

子の既存回帰を含む重複除外845 unique、72 logical negatives/81 variants exact復元。committed独立targetで恒久smoke176 unique+actual binary、config27本exact復元、external tracked clean。全子/親のcross/fresh final通過、12ACを受入。詳細はtest-resultと各子walkthroughから辿れる。

## 残る範囲
T7 operator/task.prompt/desktop routing、T8の残work binding/メモ/会話転送・Git/agent/ask/schedules/machine/remote、CLI/TUI/native desktop/Python media/残Vue、他OS/正式性能/配布更新は未完了。初回移行/旧互換/本体converterは追加していない。各taskをlocal commitし、全移行完了までpush/PRを行わない。
