# 拡張の無効化状態

`state` modelは`json` featureで提供し、画面からの無効化を単一current schemaで記録します。

```json
{"schema_version":1,"disabled":["user:demo"]}
```

2項目とも必須、schema_versionは整数1です。未知項目・重複field・重複配列要素・不正UTF8/JSON/Unicode・BOM・旧version形式・未知schemaを拒否します。変換・推測・黙示dedupは行いません。設定や承認記録を変換する処理も含みません。

keyは`user:<id>`または`project:<rootのSHA256小文字64桁>:<id>`。idはASCII小文字か数字で始まり、以降も小文字・数字・`_`・`-`だけの1〜64文字です。keyは最大137 bytes、disabledは最大256件、変更時のknown集合は最大1024件。現在のcontrollerはroot32×各16件＋user16件が上限で、knownの上限内です。

無効化は未登録なら末尾へ追加し、解除は該当を除きます。known外のuser keyは整理します。project keyは一時的なroot不在でも保持し、256件を超えるときだけ古いunknown projectから削ります。既知のkeyだけで上限を超える場合は変更を拒否し、元状態を保持します。入力文法/known件数はcloneやIOの開始前に検査します。

状態JSONは入力・出力128KiB、depth3、node259までです。root1＋version1＋array1＋256値が上限に対応します。保存は標準serializerと末尾LFを使います。有効なkeyだけを保持するprivate modelの上限により、生成される状態は128KiB以内です。Debugには件数だけを出します。

`store` featureのStateStoreは`extension-state.json`を読みます。missingは空として初期化します。読込失敗はcontrollerで全拡張を無効として扱い、起動直前にも再確認します。Corrupt/未知shape/未知版はStateInvalid、読込不能はStateUnreadableとなり、変更操作で既存bytesを上書きしません。不正記録は利用者がcurrent形式に修正するなどの対応が必要です。

保存はprivate directory/file0600、同じfdの通常file/所有者/mode/量の検査、single writer、atomic replaceを維持します。受付は保存成功を意味せず、Finished/Cancelled/TimedOut/CommitInProgressとsettlementを区別します。取消やcaller dropでworkerが実際に終わる前にbusy/slotを解放しません。screen権限やdisable受付時の失効も維持します。現Store IOの確認済み環境はLinuxです。

```sh
./scripts/smoke --state
```

production json featureだけで、メモリ内の保存形式・roundtrip・解除・retention・拒否を確認します。実Storeの隔離fileとcontroller保存・取消・権限は関連テストとRust/Node peerで確認します。

config/approval/launchはnative registration/trustへ直接接続済みです。旧raw_json等のexport/feature/未使用sourceとshared旧config-approvalを含む拡張専用fixture/generatorは削除済みです。端末互換profileと旧tools/台帳は親T3で整理します。実server/Vue/TUI/desktop、正式性能は後続です。
