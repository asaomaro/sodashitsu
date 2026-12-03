# レビュー記録: 専用会話操作

## タスク点検ログ

### T1 R1 — 独立Terra medium

CHECK: ok
FINDINGS: 0

実装authorとは別のcontextで、AGENTS本体・索引2条項・現行仕様とT1の全product差分（untracked新規moduleを含む）をread-only点検。保存/公開形式、metadata保持、操作票/期限/容量/再送、起動と回収、actor証拠と通常ID、専用本文/Enter/停止を確認。rootが一次照合と実検証を担当し、点検側はbuild/testを実行していない。

source固定ラベル `t1-integrated-v1`、manifest SHA `848434b846b73f063624623f1fdef3a27a4e9ce53168ec1e9ef542dced238af7`。この時点ではserverの実検証が進行中であり、点検0件をタスク受入やtest成功として扱わない。

T1 root検証完了: 440件のRust最終成功と通常default版の開始/送信/停止/再起動probe成功。R1後のproduct変更なし。test-onlyのpoll間隔とfixture初期化修正はtest-result.mdに失敗原文を含め記録。T1受入済み。

### T2 R1 — 独立Terra medium

CHECK: findings
FINDINGS: 2

- [must][conv:-] `conversation/actions.rs:347,395` actor未確認のObserving/agent_id:nullでも旧run readerの新しい会話を表示し得る。 / 対応: 固定actor未確認時は読取りを停止・回収して本文を取り下げ、確認後に新しく取得する。
- [should][conv:-] `linux/conversation_window.rs:542,581` 編集入口がinsensitiveの間にgrab_focusするため、送信確定後の編集入口へ戻せない。 / 対応: 操作可否と非表示を更新した後に明示操作のフォーカスを戻す。

rootの初回実コマンドは、test closureのborrow/'staticと実GTK版のkey定数参照でcompile停止。生ログをtest-resultとevidenceへ保存。これは製品実行の失敗や負対照として扱わない。上記2指摘と合わせ修正してから実検証とR2差分点検を行う。

### T2 R2 — 独立Terra medium

CHECK: findings
FINDINGS: 1

R1のactor未確認の回収と、Ready時のフォーカス順序は修正済み。
- [should][conv:-] `linux/conversation_window.rs:543,579` 同actorのUnavailableでSentが確定すると、編集入口がinsensitiveで復帰できず、局所的な復帰intentが次のReadyまで保持されない。 / 対応: v4で修正済み。送信由来のfocus intentを同じ確認済み対象の間だけ保持し、ユーザーのfocus変更や失効で取消する。49件実検証成功。実GTKと独立最終reviewへ引き継ぐ。

タスク点検は上限2回に到達したため追加taskcheckを行わず、修正と実GTKの確認を経てcross/独立最終reviewで判断する。work/タスクを増やさない。

T2 root検証完了: 49件成功、actor/draft/uncertainの対照は各1件の狙ったassertion失敗、同一保存済み正例の再実行成功。通常desktop/server/CLI buildと新候補のnative API probe成功。T2受入済み、R2後focus修正の実GTK・独立最終判断をT3/cross/reviewへ引き継ぐ。

D7のroot実検証: 49 Rust casesと普通GTKの全wrapper成功、保存済み旧普通GTKで同じfocus assertion失敗、同じ保存済み修正済み候補で再成功。T2を再受入。独立taskcheckはR2上限までの記録を保持し、D7差分はcross/fresh finalの対象へ渡す。

## cross R1 — 独立Terra medium

CHECK: ok
FINDINGS: 0

T1の所有権・認証・操作票/結果照会と、T2のreader停止/回収・未知結果・草稿・フォーカス、T3の実検証との接続を横断点検。D7の受付時focus intentとactor未確認時の表示失効、D8の移動後拒否も対象。実行と状態更新はrootだけが担当。固定形式の再提出を1回依頼し、同じR1の結果として記録した。実装変更なし。

## 最終レビュー R1 — fresh独立Terra medium

- must: 0 / should: 0 / nit: 0
- 全実装author・taskcheck/crossとは異なる新規contextで、requirementsの価値とAC、design/architecture、判断、AGENTSと索引規約、base `694851c4` からの差分を点検した。操作結果の所有、actor未確認時のreader回収、接続世代/草稿/フォーカス、保存と公開形の分離を重点確認。D7修正とD8結合証跡も対象。rootの一次照合・実行とは独立した内部点検であり、reviewerは実行・編集・状態更新をしていない。
- coverageは上流と同じ10/10、3タスクすべてAC付き、gap0。関連Rust490件成功とコミット済み外部worktreeの普通版smoke成功を根拠に受入。Linux native ELF限定を超える主張はしない。
- 差分は複数の所有責務と状態遷移に跨るため、確定コードのwalkthrough.mdを作成する。
