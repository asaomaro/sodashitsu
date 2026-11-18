# 点検記録

## 要件 R1
CHECK: findings
FINDINGS: 3
- [should] 起動失敗の接続口・認証状態の回収を AC3 に含める。 — 根拠: requirements.md:14 [conv:-]
- [should] 同UIDの別ペインから対象の識別情報を指定する場合と、同じOSユーザーの隔離を区別する。 — 根拠: requirements.md:17 [conv:-]
- [should] 外部HTTP・SSHブリッジからの直接呼び出しを AC5 で検証する。 — 根拠: requirements.md:17 [conv:-]

三点を対応する基準へ追加し、後続のフックとこの作業の初期CLIの範囲を明確にした。

## 要件 R2
CHECK: findings
FINDINGS: 1
- [should] 別ペイン試験は、呼出元の有効な出所と認証に別の対象IDを組み合わせる。認証元の欠落だけで合格しない。 — 根拠: requirements.md:26 [conv:-]

A 自身への正例に成功した出所のまま、B の pane/run を指定する条件を AC2 に追加。R2上限後の修正を設計の独立点検にも渡す。

## 設計 R1
CHECK: findings
FINDINGS: 3
- [should] 接続時のPIDを後から引く間の本人性を確かめる。 — 根拠: design.md:8 [conv:-]
- [should] 起動環境で通常認証とSSH資格をどう扱うか、実際に検証する範囲を示す。 — 根拠: design.md:7 [conv:-]
- [should] 接続の期限と受理済みHub照会の所有・実終結を分ける。 — 根拠: design.md:15 [conv:-]

数値PIDを認証に使わず、UnixソケットのOS資格と現行runの個別認証材を照合する設計に変更した。一般認証の既存除去と新しい環境の制約、期限後のHubの回収責務を明記した。

## 設計 R2
CHECK: ok
FINDINGS: 0

3件の修正を確認した。初回の点検開始と依頼の間に被覆索引と既存ソースの出所を補足しており、R1のサイズ差はこの補足で発生した。指摘の修正は件数の報告後に行った。

## 構造設計 R1
CHECK: findings
FINDINGS: 2
- [should] UIDを照合済みのソケットとHub入場を型で結び付ける。 — 根拠: architecture.md:16 [conv:-]
- [should] 接続期限や停止の後、受理済みの照会が実行されず回収される条件を固定する。 — 根拠: architecture.md:17 [conv:-]

非公開の照合済み要求の生成元と、応答先・期限・サービス停止の三条件を明記した。

## 構造設計 R2
CHECK: ok
FINDINGS: 0

照合済み要求の公開範囲と、受理済み照会の期限・応答先・停止による終結を確認した。

## 計画 R1
CHECK: findings
FINDINGS: 3
- [should] Aの有効な認証材を保ってBを指定する負例を固定する。 — 根拠: tasks.md:18 [conv:-]
- [should] サーバー側のUID不一致と、専用の一般認証環境の継承防止に実際の入力を示す。 — 根拠: tasks.md:18,30 [conv:-]
- [should] 実ソケットを占有し、通常操作と期限後・停止後の回収を観測する。 — 根拠: tasks.md:18,30 [conv:-]

T2/T4へ具体的な試験の入力と観測を追加した。

## 計画 R2
CHECK: ok
FINDINGS: 0

有効な出所・資格と別の ID、通常認証の非継承、サーバー側 UID と実ソケット占有の検証入力を確認した。

## タスク点検ログ

### T1 R1
CHECK: ok
FINDINGS: 0

厳密な一行プロトコル、値の上限、要求と応答の区別、秘密を含まない応答、JSON機能の公開範囲を確認した。

### T2 R1
CHECK: findings
FINDINGS: 5
- [must] ソケットの枠を再利用して共通 Hub 行列を占有できる。 — 根拠: crates/server/src/runtime/panes/mod.rs [conv:-]
- [must] PTY が内部で受付を閉じても終了待ちの間に running を返す。 — 根拠: crates/server/src/runtime/panes/owner.rs [conv:-]
- [should] 応答前に書込み側を閉じたソケットの扱いを仕様化する。 — 根拠: crates/server/src/runtime/pane_invocation.rs [conv:-]
- [should] 実 PTY A から対象だけを替えた呼出しを検証する。 — 根拠: crates/server/src/runtime/panes/topology.rs [conv:-]
- [should] 応答先の消失とは独立に Hub の期限切れを検証する。 — 根拠: crates/server/src/runtime/panes/topology.rs [conv:-]

投入済みの照会に独立16枠を持たせ、PTYの制御受付が閉じた場合も照会を棄却する。クライアントは応答の末尾まで送信側を維持する。応答先を維持したまま期限を過ぎた照会、繰返し切断後のHub枠、所有者の内部終了をサーバー試験に追加した。実PTY内から対象だけを替える試験はCLIと共に実バイナリで走らせる。

### T2 R2
CHECK: ok
FINDINGS: 0

専用の照会枠、制御受付終了時の失効、独立した絶対期限、送信側維持の仕様、実CLIと併せて行う別ペイン試験の手順を確認した。

### T3 R1
CHECK: findings
FINDINGS: 1
- [nit] --ca-file と通常ログイン環境の説明を HTTP 操作に限定する。 — 根拠: crates/sodactl/src/main.rs [conv:-]

ヘルプの説明を既存HTTP操作に限定した。

### T3 R2
CHECK: ok
FINDINGS: 0

ヘルプを再確認した。

### cross R1
CHECK: ok
FINDINGS: 0

wire、実行ごとの認証、CLIの呼び分け・応答相関、起動と終了の所有、および実端末の検証が同じ制約を保つことを確認した。

### cross R2
CHECK: ok
FINDINGS: 0

拡張ワーカーの取消試験が通常停止の前に実取消を観測することと、認証停止および状態の所有を確認する従来のアサーションが維持されたことを確認した。

## 最終独立レビュー R1

CHECK: ok
FINDINGS: 0

実装とは別のコンテキストで変更全体を確認し、認証・実runの所有・時間と枠・公開経路・再起動・既存CLIの接続に指摘なし。主担当は受け入れ基準6件の証拠を照合し、Linuxの実端末と独立環境での確認範囲を利用手順に明示した。正式な資源計測と他OSは上位に残す。
