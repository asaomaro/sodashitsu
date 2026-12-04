# 点検記録

## タスク点検ログ

- T1 R1 / Terra medium / CHECK ok / FINDINGS 0。共有の閉じた型・固定実行名と通常task5種の境界、二段受領と初期名、graph発行候補/スタンプ/grant/実spawn、CLIとTUIの型伝播を点検。新規AgentKindとrootの型補正・表示名照合を含む保存diffを使用。T2の追加process/manifestやT3の利用経路はまだ受入済みとはしない。

- T2 R1 / Terra medium / CHECK ok / FINDINGS 0。有界runtime/script/titleとEOF・comm、所有と同一性、23種の投影、Qwenの追加行・通常24行保持・拡張条件失効、明示状態と公開境界を点検。rootが固定15manifestの一次byte照合を実施。Amp試験の入力先だけをOSC titleへ訂正した差分の補足点検もCHECK ok/FINDINGS 0。

- cross R1 / Terra medium / CHECK ok / FINDINGS 0。共有23種と会話報告3種の境界、起動→観測→命名→表示、固定配布組の正式入口と既存UIの結線を点検。個々のtask内部と最終AC精査を重複していない。

- cross後のTUI表示補正 / Terra medium / CHECK ok / FINDINGS 0。22セルの行へ公開識別子を先頭に置き名前を続ける差分だけを点検。名前なし報告表示と子件数の扱いは従来どおり。

- 正式v1後の空画面補正 / Terra medium / CHECK ok / FINDINGS 0。可視文字のない領域に改行があるだけで汎用working規則へ一致する問題を修正。実VTの回帰は修正前1FAILを確認後、修正後に観測69件PASS。固定manifestと権限・入力経路は変更していない。

- 正式v2後のfixture終了処理 / Terra medium / CHECK ok / FINDINGS 0。23種の直接実行像を検証したら同runの所有プロセスを停止し、後のprivate実行ファイル置換・命名の試験へ混ぜない差分を確認。本体と固定配布物は変更しない。

## 独立最終レビュー R1

Fresh Terra medium。MUST 0 / SHOULD 1 / NIT 0。AC1–AC5、AC7、AC-I1–I5は実装と証拠で成立、AC6の追加種別・名前・失効も成立したが次の表示回帰を修正する。

- [should] 名前付きの物理観測担当を描く際、従来の会話報告由来の担当ラベルを置き換えている。報告担当と物理観測担当が異なる場合にも両者を区別して表示し、異なる種別のケースを確認する。— 根拠: crates/tui/src/view/tab/graph.rs:455、先行native-local-agent-names/design.md「表示と予算」。[conv:-]

## 独立最終レビュー R2（修正差分）

同じfresh reviewerがR1の指摘と直接の影響範囲だけを再点検。SHOULDは解消済み、追加MUST/SHOULDなし。報告と観測担当の別行表示、異なる種類の回帰の赤→緑、コミット済み実TTYの表示/失効を確認。全ラウンド通算MUST 0 / SHOULD 1 / NIT 0、未解消0。

レビュー補助のための別文書は増やさず、既存designの有限型/証拠/画面予算とtest-resultのAC別表・実行証拠を入口にする。新しい所有者や依存方向は追加していない。
