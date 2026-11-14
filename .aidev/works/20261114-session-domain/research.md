# 調査: session domain

## 結論と一次確認
rootがfrozen HEAD176b20258b2082fa92b70abebc07e08e3023caefの下記7ファイルを直読し、ASTから対象宣言だけ抽出、TypeScript型を消してZod4.6.5で実行した。FsSessionFile/atomicFileやserverをimportせず、実state IO無し。tools/compat/session/capture.mjsとoracle.jsonに全source hash/宣言名/110case（61受理49拒否）を保存。初回paneId宣言依存欠落でcapture失敗、追加後成功。原典tracked cleanを前後検査。

## 事実 / 実装アンカー
- A1: packages/server/src/persist/SessionFile.ts:106–190、SessionFileDataSchema。通常objectは未知key除去、groupsだけ欠落時[]、layout/repoGroupsは不正時undefined。一般entity IDはz.stringでUUID検証しない。savedAtも単なる文字列。JSON parse後の有限数値だけ受理。
- A2: 同ファイルSessionFileTabSchema:134。displayPaneIdが空/無しかつviews空ならvirtualが無いことだけ検査し、旧layout/focusの不整合を追加拒否しない。view/displayを持つ場合のみlayout leaf/worker/focus/zoom/display anchor/重複IDを検査。history実上限8（型コメントの2ではない）。split ratioに範囲制約無し。
- A3: packages/protocol/src/messages.ts:395–447、SidebarLayoutSchema/PluginTabSchema/NativeTabViewSchema/TabViewInstanceSchema。view idだけUUID、paneIdは非空、view最大16、terminalはstrict、他view objectは未知除去。projectDirはUnicode codepoint長1..4096。
- A4: packages/protocol/src/desktopAssistant.ts:61/205/215–241。bindingとlaunchSettingsはstrict、settings欠落fieldは空文字default。deviceUUIDだけlowercase変換、base36 full UUIDのnameとの一致。kindはagentStartExecutableで認識された最大64長。sessionId ASCII1..128。UUIDはZod UUIDのversion/variant条件（nil/max含む）を維持。
- A5: packages/protocol/src/agentStart.ts:8–36、commands.ts:13、display.ts:22、extension.ts:110。kind表とASCIIregex/placement7種は抽出宣言を直接実行して比較する。終端改行を含むASCII名は原典実行で拒否（capture結果を基準とする）。
- A6: crates/persist/src/lib.rs/file.rs。既存persistはdomainを所有せず有界IO/atomic/lockのみ。今回は純粋domainとして新crateを追加でき、persistやtransportへの依存不要。

## 制限 / 判断材料
Zod自体は文書bytes/ノード/再帰に有限予算を定義しない。Rustはstack/メモリ保護の明示的入力上限を公開し、超過を互換差として拒否する必要がある。JSON数値はJS binary64、未知keyもparse時に消費する。比較はJSON数値同値を使い表記1/1.0の差と振る舞いを区別する。schema認証/復元参照の修復/新規UUID生成は今回対象外。

## T1 corpus確定
324case、94受理230拒否。全必須/optional型の独立変異とUUID nil/max/version/variant、launch effort全列、欠落view項目を拡充。rootが7source hashとtracked cleanを再照合、Zod実regex本文を直読しhashをsource-audit.jsonへ記録。

## 最終corpus
T2文字数/record __proto__/uppercase max UUIDの境界を拡充し329case（97受理232拒否）、JSON parse境界の明示差2件を捕捉。source-audit.jsonを最終hashへ同期。
