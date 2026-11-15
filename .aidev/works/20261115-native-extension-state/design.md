# 設計: native拡張state

## 方針 / 根拠
research A1–A6の現行consumerと容量をroot確認済み。stateだけを標準UTF8 String/native JSONへ直接変更し、旧RawJson/Fields/UTF16読取やaliasは残さない。設定/承認/起動は別work、shared旧fixtureは他consumer整理まで残す。独立境界の置換で追加architecture不要。

## current schema / 値
必須2fieldだけの`{"schema_version":1,"disabled":["user:hello"]}`。schema_versionは整数1。unknown/missing/duplicate field、重複key要素、非文字列、不正Unicode/JSON/BOM、旧version形や未知版を拒否。native parserはinput/output128KiB/depth3/node259 (root+version+array+256)を指定。保存は標準encodeと末尾LF。

DisabledKeysはprivate Vec<String>、Default空、iterは&str、containsは&str。keyはuser:<id>またはproject:<64lowerhex>:<id>、idはASCII1–64で先頭小文字/数字、続き小文字/数字/_/-。最長137bytes。plan_set(&str,bool,&[String])とStore setter String/Vec<String>を提供。payloadを含まないDebug/error。

## retention / 有界性
disabled最大256、known最大1024 (researchA5最大528に余裕)。入力key/knownすべての文法・件数をclone/IO前に検証し、不正時は固定InvalidKey/Limit。無効化は末尾へ1件追加、解除は該当を除去。known外userは除去し、unknown projectは一時的なroot不在で失わないよう保持。257件以上になれば古いunknown projectから除去し、既知だけで収まらなければLimitで元値を保持。no-opならstateは同じ。

## IO / 失敗 / 所有
StateStoreはsame readfd/private parent/regular/mode/byte上限とatomic commit、WriterGate/OperationPool/取消/timeout/settlementを維持する。missingのみ空初期化。Corrupt/unknown schemaはStateInvalid、UnreadableはStateUnreadableで既存bytes不変更。stateのUTF8入口だけBOMを除去しない。shared helperは他のconsumer整理まで残す。controller screen管理、admission後無効化の失効、読込Fail時全disabled、起動直前再readは変更しない。

## consumer / production / AC
- AC1: A1/A3を一括型変更、native state正負/厳密shape/文法/重複/byte/depth/node/retention/debug試験、対象旧依存のroot audit。
- AC2: A2/A6のnative store試験（missing/600保存/復元、old/unknown/corrupt/BOMのFailとbytes保持、invalid input、単一writer/取消）、controller_files/runtimeのscreen/無効化/起動再確認。腐敗拒否分岐の負対照が必要ならfix-only復元+再buildで検証。
- AC3: A4 production state_smokeをjson featureだけで追加し--stateで8つ目smoke登録。全consumer compiler/clippy/fmt、隔離controller/入力peer、重要T1taskcheck/cross/fresh final、committed外部8入口smoke。task別local commit、親全体未完了を明記して次へ進む。
