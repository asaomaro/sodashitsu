# 点検・レビュー記録

## 上流点検
requirements R1=0、design R1 should2/R2=0（有界重複拒否と追加observerの過渡期、D5/D6）、architecture R1 should1/R2=0（stageと全体closeのfocus、D8）、tasks R1=0。各doccheckに件数集約。

## タスク点検ログ
T1 R1: 指摘0件。core metadata/candidate、same-lock expected digest、既存trackerのcompleted_atと使用箇所・実Store試験を独立点検。

T2 R1: should1。保存進行中のController CheckError::WritePendingがinternalへ落ちていた。Busyへ分類し、実approval lockで保留した先行write中の別intent3件をrejected/busy/effect none/write_id nullと確認。fix-only負対照失敗/厳密復元/再build正対照成功。
T2 R2: 指摘0件。WritePending分類と実HTTP追加拒否試験の修正差分を再点検。全server104件・clippy/fmt成功後、分類修正は該当実HTTP正対照とclippy/fmtで再検証。

T3 R1: must1（正常Unicode description/titleのbyte/文字数不一致）・should1（args合計・重複/空の集合の検査不足）。current Unicode scalar数+最大4倍bytesへ合わせ、args総32768bytes・重複/空・view id重複を確認。fix-only負対照で対応3試験が失敗、厳密復元後build/正対照成功。
T3 R2: 指摘0件。Unicode/登録値検査の修正差分と108件・build/負対照証跡を確認。

T4 R1: must1（close時に未送信confirmation保持）、should2（一覧の元buttonへのfocus、full JSONの周期再取得）。close時に未送信stage/candidateだけ破棄しaccepted observedは保持、backは同key button/消滅時heading、通常監視はcatalog metadataだけ・full JSONは選択/明示更新。3回帰のfix-only負対照でVue/Rust双方の実build後3件失敗、厳密復元/再build正対照3件成功。初回負対照のif(true)がTypeScript narrowingを失わせcompile失敗したため原ログを保存し、同じ実行条件を変数式で復元した負対照へ修正。
T4 R2: 指摘0件。修正後の拡張browser7件成功、既存27件は直前の31件全体で成功。通常幅/390px screenshotをrootが目視。

T5のroot回帰補正: 背景readのdisabledと消える確定/結果buttonの焦点喪失を実browserで検出。修正3箇所の負対照3件失敗/厳密復元/正対照成功。取消後の元actionへのfocusもキーボード試験で検出し、該当分岐だけ戻した負対照失敗/厳密復元/正対照成功。重要taskcheck対象へ昇格。
T5 R1: 指摘0件。製品focus補正/追加競合・keyboard試験/利用者文書とdeadlineを独立点検。修正後の拡張browser13件成功。外部committed18smokeはtest工程のゲートとして実行する（D16）。

cross R1: 指摘0件。core same-lock候補/完了時刻→live同session grant→awaitなしqueue/journal受理→typed record照合→Vue close/logout/epoch/既知IDreadの横断不変条件を独立点検。

## 最終レビュー R1
新規context `/root/extension_controls_final` がbase669c513→bd373d1の全体を要件/価値/正確性/保守/規約と実証跡で点検。外部一次照合・編集・state変更・試験再実行は委譲していない。

```text
CHECK: ok
FINDINGS: 0
```

未解決must/should/nitなし。全14AC成立。親T7/T13と正式性能/他OS等の未完了scopeは残す。
