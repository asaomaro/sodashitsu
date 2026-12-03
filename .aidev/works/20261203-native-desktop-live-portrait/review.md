# レビュー記録: 連動立ち絵

## タスク点検ログ

### T1 R1 — 独立Terra medium

CHECK: findings
FINDINGS: 1

- [must][conv:-] `conversation/status.rs:37` Updateが正常GETのUnknown/Changedと、RPC errorのUnknown/Changedを区別しないため、GTKへ正常GETで会話を開ける能力の有無を渡せない。 / 対応: 正常GETの確認を接続世代と一緒に伝え、接続/認証/観測errorで解除する。修正と同じ試験による旧実装のassertion失敗を行ってから受け入れる。

### T1 R2 — 独立Terra medium

CHECK: ok
FINDINGS: 0

正常GETの確認をget_succeededに含め、接続/認証/観測エラーではfalseに戻す修正を点検。R1のproducer型の不足は解消。rootは57件成功、実v1のproduct prefixと同一の新testのassertion失敗、元のsourceと保存済み正例library全53件の再成功、fmtとdiff検査を確認した。T1受入。通常配布物/GTKの受入はT2/T3へ残す。

### T2 R1 — 独立Terra medium

CHECK: findings
FINDINGS: 1

- [must][conv:-] `linux/live_portrait_window.rs:612` configure handlerが位置だけの変更を無視するため、WM dragで別monitorへ移動後、確定前は旧monitorのworkareaを購読し続ける。移動先のworkarea変更で再クランプされず操作部が領域外に残り得る。 / 対応: 位置変更時の購読更新と、size/area変更時のplacement補正を分離して修正する。

### T2 R2 — 独立Terra medium

CHECK: findings
FINDINGS: 1

- [must][conv:-] `linux/live_portrait_window.rs:642` 移動でmonitor購読は切り替わるが、小さい新workareaに合わせた素材/窓の縮小が走らず操作部が領域外へ残り得る。 / 対応: 監視先の更新、画像fit、placement補正を一緒に点検し、monitor変更時の画像寸法更新と実size変更後の配置補正を実装する。

T2点検は上限2回のため追加R3は行わない。修正と局所対照、実GTKを経てcross/fresh finalに判断を引き継ぐ。同じ窓配置のwork/タスクを増やさない。

### rootの普通GTK診断（coding中）

Rust61件と通常build成功後、実GTKのMovecontrols非表示と、初期位置がWM中央になる2件を観測。taskcheckのR3にはせず、同T2の実検証で修正する。位置取消はcontrols非表示により未到達であり、成功と扱わない。raw出力はtest-resultに記録済み。

root修正検証の完了: fresh Solの原因分析を受け新しいTerra contextで初期配置を修正し、取消の実size決着も補完。最終61件と普通版の配置/取消、三組の旧普通版assertion失敗→同一修正済み普通版再成功を確認した。T2を受け入れ、taskcheck上限後の修正はcross/fresh finalの対象とする。実複数monitorは未検証、T3の単一monitorの実workarea確認とpure判断を区別する。

### Cross R1 — 独立Terra medium

対象: base60fbc211からT1/T2/T3の9d666a83まで。正常GET権限のworker→GTK、世代、GET-only監査と実PID、native map/unmapのtick・workarea SourceId、destroy/child独立存続、実候補と観測claimの境界を点検。一次外部資料照合はroot、独立contextは内部整合のみ。個別点検の解消済み指摘は再掲しない。

```text
CHECK: ok
FINDINGS: 0
```

正式外部worktree smokeとfresh最終レビューは後工程で実施する。

## 最終レビュー R1 — fresh独立Terra medium

対象: base60fbc211から52b5adefまでのwork全差分。著者・個別点検・cross・debugと別のfresh contextで、要件/価値/正確性/規約/保守性、worker→GTK権限と世代、窓/SourceId/tick/子の終端、通常候補と実観測の範囲を確認。外部一次資料照合はrootが実施済み。

```text
CHECK: ok
FINDINGS: 0
```

must 0 / should 0 / nit 0。全3タスク・10受入基準を確認。複数モジュールの所有と終端が非自明なため、確定コードのレビューガイドwalkthrough.mdを作る。

### 最終レビュー R1補足 — 着地文書の独立確認

同じfresh独立Terraがwalkthrough、進捗JSON/生成Markdown、親台帳の着地差分だけを確認した。製品は52b5adefから不変。固定基準を変えずportrait-live一段階のみ135→136/225、81.67102797699813→81.80671318731021%、完全45/67を維持。証跡と観測限界の記述に追加指摘なし。

```text
CHECK: ok
FINDINGS: 0
```
