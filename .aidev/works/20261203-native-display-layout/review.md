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

T2 R1: `CHECK: findings / FINDINGS: 3`。

- [must][conv:-] 通常面からapp主面/明示ビューへ移った際、通常面のhidden/collapseが残りattach拒否となる。通常面の解除とappの資格を分離して再評価する。根拠: PaneView.vue:31、DisplayClient.attach。
- [must][conv:-] app paneは端末セル観測がないため常時compactとなり、AppPrimaryにも220px固定高が適用される。非端末paneの寸法経路と既存表示を保つ。根拠: display-pane-layout.ts:24、style.css ordinary-terminal。
- [should][conv:-] 帯の本文sizeのみを割当から引き、見出し・作者行の総高を数えていない。複数帯の実寸と端末予約を整合させる。根拠: display-pane-layout.ts:27、DisplaySurface.vue。

T2 R2は `CHECK: ok / FINDINGS: 0`。通常面とappの開閉を分離し、通常面から外れた資格を解除する処理、app・面なし端末の高さ、帯の総高とCSSの対応をfocused再点検した。点検後のテストselector修正とrootの同時刻キー順の修正はcross・最終レビューへ含める。2回上限を別名で迂回しない。

root一次点検: 同時刻の保存行をlocaleCompareで整理すると実行環境の照合順へ依存するため、仕様のキー昇順をコードポイント比較へ具体化し、上限での `-`/`A`/`_`/`a` の残り方を検査した。

T3 R1: `CHECK: findings / FINDINGS: 3`。

- [must][conv:-] pointerdownで旧端末の焦点を保つ一方、6px閾値未達ではキーを通し、貼り付けのcaptureもない。開始から終了までの入力ゲートを整合する。根拠: PaneView.vue:41–42。
- [must][conv:-] 浮動の再dockをlayout全体で判定し、端末内の浮動領域の縁で候補が出ない。実端末領域に合わせる。根拠: PaneView.vue:46、design浮動表示。
- [should][conv:-] 領域外で浮動ドラッグを終えると取消でなく丸めたrectが確定される。根拠: PaneView.vue:50。

root一次点検: dockのpointerupでも実座標を再判定せず、最後のpointermoveの候補を保存し得る。参照TSは離した座標で再判定する。また閉鎖・版交代で焦点を持った入口が消えたときの同paneの見出し/トレイ/pane見出しへの復帰が未結線。T3の修正と実イベント検査へ含める。

T3 R2: `CHECK: findings / FINDINGS: 1`。R1の3件は修正確認済み。

- [must][conv:-] DisplayClientのmetadata更新はchanged通知の前に旧FrameHostを同期閉鎖してiframeをremoveするため、PaneViewのwatchがactiveElementを読んでも既にbodyへ戻っている。iframeを除去する前の焦点所有を保持し、現在接続・paneと別の場所への焦点移動を照合して復帰する必要がある。根拠: PaneView.vue:73、DisplayClient.#metadata/#cancelSlot、FrameHost.close。

T3の2回上限を迂回しない。この修正を実イベント回帰と負対照で検証し、crossとfresh finalで独立点検する。別名のT3点検やR3は作らない。

root一次点検・実再現: 既存kittyKeyはevent-types有効時にkeyupを送るため、keydown/pasteだけの遮断ではxと取消Escapeのreleaseが旧端末へ漏れた。実Chromiumの同じ回帰入力で再現した。キー操作の所有をreleaseまで保ち、解除後の通常入力も検査する。T3のtaskcheck上限を増やさず、修正はcross/finalで点検する。

T4 taskcheck R1（D7の配置移動先選択修正を含む）は独立Terra contextで指摘0件。rootの修正前負対照と復元後成功も記録した。crossと最終reviewは未実施。

## cross 横断点検

R1は `CHECK: ok / FINDINGS: 0`。独立Terra medium contextでT1共有metadata/順序からT2配置・保存と通常/app資格、T3 closed→readyとD6焦点/キーrelease、T4 D7別面保持とCLI/SDK/GTK実経路への接続を点検した。各タスク内で解決した指摘の再計上・一次TS照合の委譲・テストの再実行はしていない。

## 最終独立レビュー R1

新しいTerra medium contextで全差分を点検。`CHECK: findings / FINDINGS: 2`。

- [must][conv:-] 高さ不足で自動非表示になった帯は、トレイを押しても表示されない。帯の割当は発行順で、選択更新はpanelのみのためAC3の到達を満たさない。根拠: PaneView.vue:27,139、display-pane-layout.ts:28。対応: codingへ差し戻して現在bandの選択と有界な表示領域を結線する。
- [should][conv:-] compact分岐では開いている帯を全てvisibleにし、design51の上下合計1/3以内の制約を適用していない。根拠: display-pane-layout.ts:26、design.md:51。対応: codingへ差し戻し。design54の独立区画は無制限の高さの例外とは明記されていないため、上限と到達の両方を実証する。

### T5 taskcheck R1

`CHECK: findings / FINDINGS: 1`。型検査0・関連unit11成功後、rootが指摘内容を一次照合した。

- [must][conv:-] 明示選択のない初期状態で、希望高が予算を超えた帯も部分表示する必要があるという指摘。根拠: display-pane-layout.ts:29。対応: **不採用（根拠不成立）**。design51は空間不足の一時非表示を認め、54はトレイからの到達を求める。既存display-layout.test.ts55–57はheight420/size80で初期非表示、height600で表示を明示検査。D8とSol内部案も明示選択帯だけの部分割当としている。今回のfinal R1mustは非表示自体ではなくトレイから本文へ戻れないこと。初期に全部非表示でもトレイで選べば有界scrollで到達する実compact回帰を行い、最終focused R2で修正の妥当性を再点検する。指摘件数は修正・不採用の判断前にCLIへ1として記録し、0へ書き換えない。

T5 taskcheck R2は `CHECK: ok / FINDINGS: 0`。D10のwide/compact別予算、帯だけの選択時fallback、float fallback再配分とpanel選択独立をfocused点検した。T5の2回上限へ到達し、以後の修正判断は最終focused R2へ渡す。

Cross R2（2/2上限）は `CHECK: ok / FINDINGS: 0`。T5の帯選択→共通割当→PaneViewのmax-height/visible→既存renderer資格、panel選択との独立、固定配布の実CLI/ブラウザーと負対照の継ぎ目をfocused点検した。T5単体指摘の再掲や外部一次照合・実行の再委譲はしていない。以後は最終focused R2へ渡す。

## 最終独立レビュー R2（修正差分）

R1と同じ独立contextのTerra mediumで、R1の帯2件の解消と `b019e2c3..98ea7cc0` の修正差分だけを再点検した。`CHECK: ok / FINDINGS: 0`。帯の選択・高さ制限と関連する検証記録を確認し、今回の修正差分に残るmust/shouldは0。既存の周辺欠陥を新たに広げる点検や、一次TS照合・テストの再実行はしていない。R1の指摘件数は履歴から消さず、review承認は通算must1/should1/nit0で記録する。
