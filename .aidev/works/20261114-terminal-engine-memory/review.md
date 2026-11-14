# 点検記録

requirements R1 CHECK ok/FINDINGS0。内部整合のみ、primary照合はroot。

design R1 CHECK ok/FINDINGS0。

tasks R1 CHECK ok/FINDINGS0。coverage4/4 gaps0。

## タスク点検ログ

T1 R1 CHECK ok/FINDINGS0。rootの宣言hash一致/4scenario/GC/exit/出力guard実行と別contextの内部点検を通過。

T2 R1/R2 CHECK ok/FINDINGS0。R1と並行したclippyのnever_loop/collapsible_ifを修正し、最終stdin wait/EOF/dropの不変条件をR2で再確認。四scenario/invalid args/control/EOFを実行。

T3 R1 should2: pipe cleanupで失敗rawを失う、checkout HEADをbinary provenanceと誤表示。CLI記録後に回帰test/負対照と修正を行う。

T3 R2 CHECK ok/FINDINGS0。pipe終了失敗でもraw保持する不変条件を再確認。fix-only負対照/厳密復旧と30perf tests/8trialsmoke-r2成功。旧t3-smoke.jsonは修正前証跡でsourceHeadは当時checkout値（binary provenanceではない）。最終証跡はr2を用いる。

T4 root: 72trial/108phase/540samples/失敗0、全子process正常終了。原典HEAD/clean/7source hashと測定artifactSHAを再確認。32端末履歴で約24〜26%増を報告し、親T3未完了・保持表現最適化へ継続。doc/evidenceのみcrossへ。

cross R1 should1: profile11の追加Unicode11Addonがmanifestのversion/artifact hashから欠落。CLI記録後に全loaded packageのartifact provenanceを揃え、rootで実測時の依存物が不変であることを確認する。

cross R2 CHECK ok/FINDINGS0。3packageの生成manifest/prelaunch hash検証/実測補足/文書が整合。子code不変・31perf tests・8trialcross smoke成功を確認。
