# レビューガイド: 担当観測core

## 変更概要 / 目的
所有するPTYと実前面の有限材料から、担当UUID/種類と画面の推定を分けて返す。Coreだけの着地で、認証/HTTP/Vueと移行全体の完了ではない。OS所有→画面/判定→担当遷移を跨ぎフローも非自明なため、このガイドを付ける。

## 重要ポイント / 主要な変更箇所
- `crates/pty/src/linux/observation.rs:51` — constructorはowned Ptyだけ。root/前面/session/tty/祖先/世代を前後照合し、proc全走査や任意PIDを受け付けない。FDとraw材料は非Serialize/非Debug。
- `crates/pty/src/linux/observation/proc.rs:170` — rootの初回exeをcurrent候補へ再利用しない。pinしたdirをdupし現在の実行ファイルを別途照合する（T2 R1回帰）。
- `crates/agent-observation/src/screen.rs:10` — active下部だけ、glyph/combiningの実byteを課金。履歴/属性/link/title全文を複製しない。同期途中/予算超過はunknown側。
- `crates/agent-observation/src/process.rs:49` — literal native種類、versioned Claudeの限定補助、最外担当。独立候補や識別材料の矛盾は曖昧。
- `crates/agent-observation/src/tracker.rs:73` — actual probe/run/closed/時刻/expiryを確認。same processだけUUIDを維持し、失効/不明/交代で破棄。stateは許可/readyではない。
- `crates/agent-observation/src/model.rs:193` — strict JSON/UUID/version/時刻/statusとagent/evidence整合。raw画面/PID/argv/自由例外をwireへ出さない。

## 処理フロー
```mermaid
flowchart LR
 P[owned Pty / pinned root] --> S[bounded proc sample]
 T[active terminal] --> V[bounded glyph snapshot]
 S --> K[kind / outer candidate]
 K --> R[run/probe/expiry / Tracker UUID]
 V --> E[screen inference]
 E --> R
 R --> D[strict summary DTO]
```

## リスク / 未検証
Rootが一次資料/依存を直読し、独立点検はcode/内部整合を担当した。73 unique tests、42 logical/43 variantsと別committed targetの実exampleを検証。childrenの完全性/画面の真正性/モデルready/観測間の見えない交代は証明しない。actual caller/owner worker/HTTPとserved DOM、他OS/正式性能は兄弟・親へ残る。
