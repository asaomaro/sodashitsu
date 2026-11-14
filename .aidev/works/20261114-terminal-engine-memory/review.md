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

## root 要件・価値・規約点検
AC4項目の入力/実測/raw/失敗/次方針を追跡。多数端末時の採用リスクを実測で検知し、互換機能を削らず次の保持表現最適化へ繋げるため目的に適合。実サイズから削減率を推測せず、formal製品予算/OS/実PTYを未達と明記。Node拡張/Python/Vue/local task commitの方針は維持。計測プロセスだけを明示的に作りfinally終了し、原典/live/state不変更をrootで確認。別context最終reviewと外部smokeを待つ。

## 最終レビュー R1
- [should][conv:-] tools/perf/terminal_engine_memory.py:184 manifest entryだけでなく実際にloadするentryを固定する必要がある。独立fixtureで旧entryが残るsymlink切替を再現。rootは直接entryへ固定し、同じ切替の回帰testと再reviewを行う。その他の内部指摘なし。

R1対応: childの3package loadを記録entryの絶対pathへ固定。小さいpure loader helperを追加し、旧entryを残すsymlink A→Bで実production生成を検証。旧name-based loadへfix-onlyで戻すとb bとなり対象runtime assertionで失敗、exact bytes復旧後a aで成功。32perf tests/8trial実smoke通過。既存72trialのrawは旧artifactの記録として不変、新toolは同じ3package/宣言を使うがloader行が変わるためchild hashは別で記録する。T3/crossは2回上限なので追加taskcheckせず最終R2で不変条件全体を確認する。

## 最終レビュー R2
CHECK: ok
FINDINGS: 0

R1should1修正を不変条件全体で再review。manifest/preflight/直接entry load、負対照、新旧artifact/測定証跡、終了/失敗raw/GCphaseが整合。追加must0/should0/nit0。
