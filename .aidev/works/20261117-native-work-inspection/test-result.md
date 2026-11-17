# 統合テスト結果: current PJの規約・スキル参照（進行中）

## 子の受入と親で追加したもの
01-core/02-runtime/03-uiは全てreview承認済み、parent/全子のstrict verify OK。子の既存回帰を理由なく全再実行せず、親では実Root/Source/revision/current API/served Vueの結合を追加する。

- `work-inspection-family.spec.ts`:2 unique actual private browser pass（parent-browser-initial.log）、typecheck pass（parent-typecheck.log）。
- global user SKILL本文を読み、Sourceのpath/revisionを変えずPJ directoryだけを実rename/再作成すると旧readをwork_changedで拒否。actual Source revision同値と同じworkspace UUID/PJ文字列/実PTY runを確認し、manual refreshの新catalogueで同じglobal本文を読める。
- 明示CODEX_HOME rootが無い時にcatalogueを得て、後からrootと規約を実作成すると、SKILL本体が不変でも旧readを拒否。refreshで新engine規約を読み、後のAGENTS.override.md出現でも同じ検査→manual refresh→actual優先本文を確認。初回移行・旧互換・暗黙fallback無し。
- PJ変更前提のactual GUI connectionはブラウザ受信のnative welcomeだけ、sessionはprivate serverの実login。画面の合否はDOM/ブラウザの要求・応答/focus/実clipboard/送受信framesで観測。任意root/grantを捏造しない。

## 合格件数と負対照
子と親の重複除外合計845 unique = Core47+関連file16+server lib336+Vue411+新機能browser16+関連files/端末browser19。依存の同じtestsを重複加算せず、子で確認済みの既存回帰の記録を含む集計。親で845全部を再実行した意味ではない。今回追加は2件、正式committed外部smokeは後述へ追記する。

有効負対照はCore29 policies/30 variants、runtime25/32、UI18/19でfamily計72 policies/81 variants。各actual build/実行/named assertion failure/exact bytes+SHA復元を子の生logへ保持。T3 phase action timeout等の試験補強前・test仮定誤り・compile errorは有効negativeへ加算しない。親追加は子で負対照を確認したroot/priority guardの実全結合を検査し、新しい別guardの負対照を装わない。

## 受け入れ基準の結合確認
| AC | 確認した結合 |
|---|---|
| AC1 | actual auth/current PJ/owner/Source epochとUI latest。親でlogical PJ/revisionが同じでもphysical差替えをglobal readに適用 |
| AC2 | Coreのfixed sources/metadata/YAML/path/link/UTF8/byte/depth、runtime私有root注入/有限保持、UI partial/source。親で明示missing engineと優先規約の後出現 |
| AC3 | Codex/Claude/規約/skill/resource/hash/plain text。親で旧確認の拒否→明示更新→実engine/override本文を確認 |
| AC4 | Core/IO owner/finite records・queue・deadline/TTL・cancel/actual settlement/lease/stopとUI one actual promise/非再送、既存PTYの継続 |
| AC5 | strict current DTO/auth先行/固定error/no secret、同runtime/owner/PJ、mutations exact復元、旧reader/互換wire/架空grant無し |
| AC6 | actual FS→session/PJ API→served Vueの選択/本文/資料/back/manual更新。親でglobal root/physical PJ/rule priorityまで全層を結線 |
| AC7 | 各重要taskcheck/cross/fresh final・actual negatives、committed独立targetの恒久smoke。親cross/finalは後続へ |
| AC-I1 | native open/close、PJ未設定の案内だけ、実要求を送らない |
| AC-I2 | kind/refresh/item/resource/backとpartial/changed/manual refresh、late/close/PJ ABA/logout/復帰で古い結果を採用しない |
| AC-I3 | Tab/Shift+Tab/Enterで本文/資料/back/close、IME中Escape非閉鎖、実clipboard、readonly本文 |
| AC-I4 | open/closeのfocus、hidden openerの現在操作へのfallback、遅延/別dialog/種別/無関係publicationで非奪取、390pxと長いmetadata |
| AC-I5 | modal中のkey/paste/wheelをPTYへ漏らさず、既存input/terminal widget/run/clipboardを維持、閉鎖後に再送しない |

## 親ラウンドの失敗の証跡
このラウンドでは失敗が発生していない。子の仮定失敗/修正前/負対照は各子test-result/logに記録済み。UI外部smokeの旧172/156は算術誤りで、Rust107+Vue53+browser14=174（service/UI158+関連file16）へdoc-only独立再reviewで訂正。raw合否と重複除外551は不変更。

## 起動確認（smoke）
親のfamily追加2件を含む恒久--work-inspectionをcommitted外部worktree/独立targetで実施し、結果を追記する。

## 未検証の穴
operator/agent起動/操作、machine/SSH、メモ/会話転送、CLI/TUI/desktopと残Vue、Git/agent/hook/fork/usage/ask/schedule/remote desktop等の上位残機能、他OS正式受入/正式資源比較/配布更新は未完了。本familyだけでT7/T8や全Rust化を完了扱いにしない。system admin実在環境のprivate process/browserは走査前fail、private admin単独HTTPは子で受入。実HOME/実資格情報/稼働server/PTY/元repo/固定参照は変更しない。
