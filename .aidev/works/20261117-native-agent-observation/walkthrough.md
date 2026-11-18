# レビューガイド: 所有PTYの担当観測

## 目的と構成
現在のworkspace/pane/runの実前面に担当を結び、有限のscreen evidenceから状態を推定し、actual HTTPとreadonly Vueへ返す。観測は権限/モデル準備完了/実reportではない。

```mermaid
flowchart LR
  user[明示open/refresh] --> vue[one actual HTTP / epoch / context / 3UUID]
  vue --> http[actual Cookie / strict bounded request]
  http --> hub[current caller / Source / pane / run]
  hub --> owner[actual owner / revision / foreground / stop]
  owner --> worker[global2 / run1 / finite proc IO]
  worker --> pty[owned probe / proc generation]
  worker --> final[ownerの最終current採用]
  final --> core[finite Screen / Tracker / UUID / evidence]
  core --> reply[strict reply / safe fixed error]
  reply --> vue
  vue --> dialog[推定・根拠・5秒失効 / no input]
```

## 割れ目で見ること
- 01-coreは任意PID constructorを持たず、owned probe/sampleと有限active screenを消費する。Trackerは連続一致した実process/foreground/kindだけUUIDを維持し、unknown/失効/停止でclear。
- 02-runtimeのSource bindingはrun活性そのものを証明しない。Hub/owner本人がactual handle/runを照合し、worker中もPTY/input/resize/stopを処理、最終current/closing/revision/foreground/grant/deadline一致時だけ採用。実IO終結前にpermit/StateFiles所有を返さない。
- 03-uiは3UUID+epoch/context/generationを再照合し、open状態を一箇所で所有する。raw publicationをVue coalesce前に失効し、close/切断/hidden/対象変更で古い結果を再表示しない。期限は破棄だけでpoll無し。
- native dialogの結果欄は期限後も同一DOM、本文は空にする。focusを失わず、過去snapshotを保持しない。JS/CSS双方の実served bytesをビルド成果物へ照合する。

## 正式証拠
各子test-result/reviewと親test-resultを参照。122論理134variantの実guard陰性、正常union969（全製品総数ではない）、親committed独立target ef5aab1 の64unit+14browser+runtime process1=79成功。Rust product不変の全server397/core73を再実行せず、親は全段のstop/newrun/native restartで結合を確認。実モデル/他OS/正式PSS・CPU/残CLI-TUI/desktop/control等は未受入。全移行は継続する。
