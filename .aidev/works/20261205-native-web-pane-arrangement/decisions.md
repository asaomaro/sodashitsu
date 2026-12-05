# 判断
- D1: ユーザー継続許可によりfull/autonomous。利用操作「同tabの配置整理」を1work、通常3taskで進める。APIや辺ごとにworkを分けない。
- D2: 既存Rust/TUI配置のdomain/ownerとWeb screen/transportを再利用し、Vueの選択/確認/結果復帰をつなぐ。既にある比率調整・別tab移動は作り直さず、旧互換や新汎用移動基盤を増やさない。
- D3: 上流Sol medium、実装/準備/独立点検Terra medium。rootが一次照合、全実行、state/metrics/checkbox/Gitを担当。各task/fix commit/push、正式結合/fresh final/strict後no-ff main merge/push、PR不要、leaf deliverで止めない。
- D4: 変更機能のunitを一度＋committed別WT正式結合。重要な所有/権限taskだけtaskcheck、test/docsのみcross、fresh finalと修正再review必須。新機能の一律guard変異はせず実不具合修正の回帰REDのみ。private HOME/tmp/XDGはrepo外0700、実UID、既存release targetを使う。

- D5: researchでArrangeと既存Web screenが同じscreen()を使うこと、source/peerはlayout葉順、Replaceはzoom解除で可視runが追加され得ることを確認。通常公開は既存owner/型のまま、normal grantを明示し保護拒否は現行target_changedを使う。責務移動や新owner基盤はなく、独立architectureは挟まない。

## D6: 点検で見つかった再照合中の切断を実ブラウザで回帰確認する

T2 R2で、Verify不一致の後に現在のsource/peerを読む途中で切断するとcheckingに固定される不具合を検出した。taskcheck上限を増やさない。合格済み単体・buildの現時点をT2未完了の診断コミットに保存し、同ソースの固定配布候補で実browser REDを先に取る。回帰fixtureの追加だけをT2の検証作業として先行し、T3本来の利用操作fixture・手順はT2修正後に行う。改修後は該当差分と影響を独立最終レビューへ渡す。全体単体セットやサーバ試験は重複しない。

## D7: 通常3シナリオと切断回帰1件を正式smokeへまとめる

設計の通常3利用操作に、点検で見つかった切断の実回帰を独立1ケースとして残し、計4件を別worktreeの正式smokeで一度実行する。複雑な1ケースへ押し込まず、成功済みの単体/Rust範囲は繰り返さない。描画はflat keyed PaneLayoutと既存view/reconcileを使い、共通rendererへ手を入れていない。

## D8: 正式R1のfocus失敗を狭い所有判定とDOM維持で直す

実browser R1は切断回帰1pass、通常3操作がfocus/閉鎖で失敗した。①native dialogを閉じた際、無効なopenerへ戻れず確認ボタンのfocusがDOM除去後bodyへ移る。元dialog内の要素が取り除かれた場合だけ、focus世代不変と同一選択/接続/view/runを条件にbodyへの移動を許す。②Verifyのfocused buttonをchecking/restoringでも維持し、aria-disabledと段階判定で二度送らない。元選択の世代はawait後も確認する。正式R1の生失敗を修正前に保存し、Webbuild成功。変更していない切断回帰のpassと191unit/Rust3は保持し、R2は影響する通常3件だけを正式に再実行する。独立再レビューはfresh finalで最終全差分と併せて行う。

## D9: 停止sourceのrun_idは消去せず停止前後の状態を照合する

正式R2はfocusの通常2ケースがpassし、停止source置換も見出しへ戻った。未到達だったfixtureのnull期待だけが失敗した。rootがhub.rs:318–331を直読し、statusはhandle/error/exitから決まりrun_idは独立して保持される現行契約と照合した。停止UI完了直後のstatus/runを記録し、置換後も同一であることへ試験だけを直す。前focus修正からの製品退行ではなく、誤った旧fixture期待の露見である。通常の新規runを起こさず、停止を保つことをより直接に検証する。製品とcandidate-v3は不変更で、正式R3は停止置換1ケースだけ。
