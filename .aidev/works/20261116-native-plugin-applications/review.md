# 点検記録

## requirements R1
plugin_apps_requirements_doccheck: CHECK: ok/FINDINGS: 0。requirementsのみの内部一貫性点検、12ACと入力出所/scope/相互作用を確認。共有domain/Hub/実run/公開操作/通常保存/UI規範の不確実性があるためresearchへ進む。

## design R1
- [should] Full時の再試行とsend closure最大一回の対象が曖昧との指摘。CLI report後、最大一回を各guard付き試行内とし、成功enqueueはevent寿命で一回、Fullは未送信の同一event/同一targetを既存pumpの進行待ちでdeadline内だけ再試行、毎回全guard再検査・失効で破棄と明記した。[conv:-]

## design R2
修正節と影響だけの再点検はCHECK: ok/FINDINGS: 0。Fullで未送信の再試行と成功配送一回、各回current guard/同target/deadlineを区別した。12ACに対応する構造境界をarchitectureへ落とす。

## architecture R1
- [should] 図のDomain→Pureが本文のapps→domain依存と逆との指摘。report後、図を利用/参照方向と明記してPure→Domain、Hub→Domain、Frames→Displayに揃え、本文の禁止依存を変えず修正した。[conv:-]

## architecture R2
図の利用/参照方向とcrate依存禁止の整合を再点検しCHECK: ok/FINDINGS: 0。共有domain/host/runtime/CLI/Vueをtasksで段階分解する。

## 親tasks R1
plugin_apps_parent_tasks_doccheck: CHECK: ok/FINDINGS: 0。5子の凍結境界/直列依存・12ACと親integration-onlyの射程を確認。CLI coverage struct0/cover0。

## 親cross R1
plugin_apps_family_cross: CHECK: ok / FINDINGS: 0。CLI report済み。実run/grant/typed event/codec/domain/GUI境界を確認し、literal契約とactual結合の証拠を区別した。

## 親最終レビュー R1
plugin_apps_final_review（fresh context/read-only）: CHECK: ok / FINDINGS: 0。家族diff caa32ef..0aa7e00、親12AC/producer→consumer契約、全子の未結合穴と親の閉鎖根拠、追加のdocs/walkthroughを確認した。実session/ConnectionGrant分離（http/apps.rs:34, apps/grants.rs:41）、typed final-send（controller/pump.rs:385, apps/delivery.rs:29）、actual保存とSource公開（panes/hub.rs:179）、Vue一送信/epoch/known（app-operations.ts:66, client.ts:539）、CLI試行後HTTP失敗unknown（operations/network.rs:175）に横断不整合なし。局所の子reviewは重複せず、test/build/元repo調査は行わない。親review通算must0/should0/nit0。上流doccheckの指摘を最終review件数に混ぜない。
