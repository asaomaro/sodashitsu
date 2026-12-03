# レビュー記録

## 上流の独立点検

### requirements R1 — Terra medium

```text
CHECK: findings
FINDINGS: 2
- [should] AC-I1/I3にグラフを閉じる具体操作が足りない。選択解除後のEscと通常画面への復帰を明記する。[conv:-]
- [should] ABS指定起動、実行回数、fork由来と編集可能線の区別がscopeにあるがACで検証されない。観測可能な基準へ含める。[conv:-]
```

Solへ要件差分のみ修正を引き継ぐ。

### requirements R2 — Terra medium

```text
CHECK: ok
FINDINGS: 0
```

R1の閉じるキー・状態ディレクトリ・回数とfork線の区別を修正。内部一貫性を点検し、一次参照の照合はrootのprimary-notesに分けている。

### design R1 — Terra medium

```text
CHECK: ok
FINDINGS: 0
```

内部点検と別にrootの一次設計点検で、supervisorを追加要求に含めて受理する一方、その段階がclientの後送に依存している点を修正対象とした。フォームを閉じた後も受理済みの一連の効果を所有する境界をサーバーの既存jobへ揃え、active処理の有限上限と新要求の型/bytesも明記してR2で点検する。

### design R2 — Terra medium

```text
CHECK: findings
FINDINGS: 1
- [should] 20秒期限または資格失効が作成後・起動前、または起動後・監督保存前に生じた場合のphase/reason/continueを定義し、確実な未適用と不明・既知locationを区別する。[conv:-]
```

内容を変えず固定返却形式だけを再提出させてからreportした。上限2回のため3回目のdoccheckを重ねない。Solに最小の状態表を補わせ、rootが契約とsourceを再確認し、同じ契約をarchitectureの責務と状態表・独立点検に引き継ぐ。残る疑問はdecisionsと最終reviewにも残す。

### architecture R1 — fresh Terra medium

```text
CHECK: ok
FINDINGS: 0
```

サーバー追加ジョブの期限・資格失効の状態表と既知location/継続の責務をarchitectureへ明記し、design R2からの確認事項を引き継いだ。親管理WSと一つの窓の所有、通常の入力復帰と外側TTYを重ねない構造を独立点検。引用先のsourceはrootが直接確認した。

### tasks R1 — fresh Terra medium

```text
CHECK: ok
FINDINGS: 0
```

4タスクの依存・対象・12AC対応と検証分担の内部一貫性を確認。rootも実物の関数・再利用fixtureの存在を確認し、coverage strictの12/12・gap0を確認した。

## タスク点検ログ（coding）

### T1 ラウンド1

- [must][conv:-] `crates/tui/src/view/tab/graph.rs:204`・`:225` 送信先が送信元の左側でも終点を常に `>` で描くため、連携の向きを誤認する。 / 対応: 未修正。実行中のソース固定を解除した後に修正し、左右の方向の関連試験・再点検を行う。

R1指摘の根拠訂正：reviewerが初報の「矢印の向き自体が逆」を撤回。宛先左辺への `>` は正しいが、送信元が右側だと最終区間が宛先ノードを横断し、後描画で線が上書きされ矢印が切り離される。最終返却 `CHECK: findings / FINDINGS: 1`。件数は増やさない。根拠 `graph.rs:232,249,282`。rootは A.x=32、B.x=2、幅24なら終点x=1、mid=28、B内部x2..25を最終区間が横断することをソースで確認した。

### T1 ラウンド2

R1の接続端・矢印の修正と直接の描画影響、root照合で修正した子数・App・拡張キーを再点検。`CHECK: ok / FINDINGS: 0`。R1指摘はコード修正済み。rootの修正後試験は実行中であり、この独立点検の結果だけで試験通過・タスク完了とはしない。

### T2 ラウンド1

- [should][conv:-] `crates/tui/src/view/tab/graph.rs:458,505,568` 窓で外側端末をリサイズして閉じた後、窓を開く前に取得したsizeでグラフを描く。resize通知は窓が消費しており次イベントまで描画とmouse座標が実寸とずれる。 / 対応: 未修正。戻り先の描画前に現在のsizeを得る修正と再点検を行い、T4の実TTYで窓resize→閉じる→graph描画・hitを確認する。

### T2 ラウンド2

R1の修正差分を再点検。window戻り直後にlayout/epochを無効化し、BackおよびToTab失敗は外側loopの最新size取得を必ず通す。`CHECK: ok / FINDINGS: 0`。R1の指摘はコード修正済み。実TTYの窓resize→close→graph最新描画とhitはT4で観測する。

### T3 ラウンド1

- [must][conv:-] `crates/tui/src/view/tab/graph/forms.rs:328,895`・`crates/server/src/runtime/operator_requests/graph.rs:149` 追加先タブを切り替えると新optionsを要求するが、同sessionの未使用IDでBusyとなり元候補も消える。閉じて開き直しても5分の期限まで追加不能。 / 対応: 未修正。未受付の同owner候補だけを新optionsで差し替え、旧IDを無効にする。受付済み操作・他ownerは保持する。rootもLedger::issueのpending-owner拒否とUI options_commandの消去を直読し確認した。

### T3 ラウンド2

R1の同owner未受付nonce置換と、その容量・他owner/受付済み保持・旧nonce拒否の直接影響を再点検。`CHECK: ok / FINDINGS: 0`。R1指摘はコード修正済み。サーバー関連試験は別途実行中であり、この点検だけでT3完了にはしない。

T1追加差分（D10）: 縦配置の上下portとy中点の経路、最終セル回帰を追加。関連44件通過、実旧関数でassertion失敗、source完全復元と同一保存済み修正binary再通過。規定2回のtaskcheckを延長せず、cross/独立最終reviewの点検対象へ明示する。

## タスク横断点検 cross R1

- 独立Terra medium / CHECK: ok / FINDINGS: 0。T1〜T4をまたぐscreen/watchの改訂、parent/child投影と入力所有、form/accepted job/保存受付、D10の追加差分を点検。外部一次資料の照合はrootが担当。全体のfresh final reviewは別途行う。

D13追加差分: 旧pending idへの返信でcallerが無条件activationしていた機構を修正。stateful実Form/production helper回帰と旧policyの実assert負対照、同一保存fixed test binary再通過済み。実decoderの補完、cross R2とfresh全体reviewは未了。T3 taskcheck R3は新設しない。

## タスク横断点検 cross R2

独立Terra medium（既存cross担当、実装者とは別context）。D12の単一reader排出、D13の返信IDとactivation、正当なsettings読戻し完成frameを待って旧Update返信を解放するT4差分を含め、work全体のタスク間不変条件を再点検。実行・編集・外部一次照合は委譲しない。返却は `CHECK: ok` / `FINDINGS: 0`。CLI report済み。タスク単位R3へ延長せず、独立最終全体reviewは引き続き別contextで行う。

## ラウンド1：fresh独立最終レビュー

実装・taskcheck・cross・debugの担当と異なる新しいTerra medium contextで、base d444249aから9c623ccfまでの全work差分と正式v3証拠をレビュー。要件・価値・正確性・規約・保守性の観点で、受付済み処理/重複/continue、保存の実admission、描画確認/ACK/入力所有、旧返信と画面遷移、有界な配置、統合境界を重点的に確認した。対応が必要な指摘0件（must0/should0/nit0）。AC1〜AC7とAC-I1〜AC-I5は実TTY・unit/WS・Vue/CLIを組み合わせた記録に対応し、具体的な未充足条件は見つからなかった。

900 distinct successes・既存preview診断失敗1・ignored8を全スイート通過と取り違えない。レビューは大きな差分のリスクを重点的に読んだもので、全分岐の逐行証明ではない。実行/編集や外部一次照合は委譲せずrootが担当した。rootはD8の同期pool.startを覆うwith_held_login、graph_addの受付後owner、D13 helperの実呼出を再直読し、正式v3の全入力不変/設定完全復元と生出力を確認した。

補助文書は複数責務と状態遷移を跨ぐためwalkthrough.mdを作成する。
