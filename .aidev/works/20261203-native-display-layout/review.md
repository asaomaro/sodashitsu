# レビュー記録

## 上流点検

- [should][conv:-] requirements R2、背景の「並びを調整」が手動並べ替えに読める。対応: report後に背景を配置・大きさと表示面の選択へ修正し、F2/AC2と一致させた。R1は指摘0。requirementsの2回上限を迂回せず、design点検で前提の一致も確認する。

- [should][conv:-] design R1、選択した同側の面をたたんだ後に、まだ有効なIDを選択として本文表示するか次の開いた面へ移るか未定義。対応: 開いている有効な選択を優先し、なければ発行順の開いた面へ移る規則を明示。
- [should][conv:-] design R1、四辺の選択からコンパクトの1面へ移るときの選び方と、再拡張時の扱いが未定義。対応: コンパクトの全panel候補・最後の明示選択・自動変更は履歴不更新・再拡張時は各側の明示選択へ戻る規則を明示。

design R2は `CHECK: ok / FINDINGS: 0`。12/12 ACのdesign入力をcoverageで確認済み。

architecture R1は `CHECK: ok / FINDINGS: 0`。rootはD4の一次照合に加え、DisplayClientの本文取得→ready→実応答時renderとclosed/ACKの現在経路を直読して図との対応を確認した。

- [should][conv:-] tasks R1、検証中のソース不変更と負対照の一時変更の関係が不明瞭。対応: 正例固定の不変更と、編集停止後にrootが実施する限定変異・実ビルド・復元を区別した。

tasks R2は `CHECK: ok / FINDINGS: 0`。4つの直列タスク、12/12 AC、struct/cover gap0を確認した。

## タスク点検ログ

T1 R1は `CHECK: ok / FINDINGS: 0`。実装者とは別のTerra mediumで共有型・CLI・発行順と回収・管理配信・Vueの正確性と規約を点検した。runtime実行の根拠はrootのtest-resultを参照する。

T1 R2は `CHECK: ok / FINDINGS: 0`。追加paneテストの末尾LF修正のみを独立再点検した。正例と負例が同じ実フレーミングを通り、正例の成功とedge検査が入口での一律失敗を排除する。製品parser変更なし。
