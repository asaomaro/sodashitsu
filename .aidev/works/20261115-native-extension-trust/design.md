# 設計: native承認core

## 方針 / 根拠
research A1–A6をroot確認済み。trust feature(registration+sha2)のpure恒久的coreを追加し、旧config/approval/Storeへ委譲・変換しない。次workで全consumerを直接切替して旧moduleを削除する。単独modelの小leafで既存IO/thread/状態所有を変えないため追加architecture不要。

## fingerprint / instance key
Digestはprivate32bytes、厳密な小文字hex64桁from_hex/to_hex。Debugは本文なし。fingerprint(root:Option<&str>,entry:&native Entry)はdomain bytes `sodashitsu/native-registration/v1\0`、scope tag1byte（user0/project1）、root byte長u64 little-endian、root UTF8、entry.to_jsonのcanonical bytesを順にSHA256へ入れる。userはrootNone、projectはSome(absolute root)必須、逆はScope error。rootは4096bytes以内・controlなし・現在OSのstd Pathでabsolute。idや実行/引数/許可/表示/cwd/description/enabled等の全登録fieldとscope/rootが含まれる。実rootのcanonical化と信頼はIO側の責務。

instance_keyも同scope/root検査後、user:<entry id>、project:<SHA256(root UTF8) lowercasehex>:<entry id>。通常のdisabled state文法へ収まる。旧fingerprintを併用しない。

## current schema / 型
必須schema_version整数1とrecords配列だけ。各recordはroot/id/decisionだけで同identity(root,id)一意、decisionは単一stateで以下のどちらか。

- approved: `{state:approved,digest:<hex>,at_ms:<u64>,entry:<native Entry>}`。entryはProject scopeで全検証し、id一致とfingerprint(root,entry)==digestを確認。
- denied: `{state:denied,digest:<hex>,at_ms:<u64>,previous:<native Entry|null>}`。previousは必須、native Project entryで同id、表示資料であって許可に使わない。

すべての保存field必須、unknown/旧shape/重複field/identity/不正UTF8/孤立surrogate/BOM/非有限を拒否。数値時刻はu64整数0〜MAX、文字列日付や1.0/負数を受けず、大小で権限を決めない。native Entryは通常defaultを持つcurrent登録型なので、snapshotのcanonical化でもその同じ型を使う。Document/Recordはprivate値、読み取りgetter/Serializeだけ。公開Document/RecordへDeserializeを実装しない。DecisionとEntryは共有参照からのみ取得。Error固定enum、Debugは件数/state等だけ。

## pure変更 / lookup
Document::defaultは空。ChangeはApprove{root,entry,expected,at_ms}、Deny{root,id,digest,at_ms}、Revoke{root,id}、RevokeApproved{root,id}。root/id/entry scopeとexpected fingerprintをclone前に検査、失敗時は元Documentを保持する。

Approveは現在登録snapshotとdigest/時刻へ単一decisionを置換。Denyは常に単一deniedへ置換し、同digestの古い承認にも勝つ。前approvedのentry（または前deniedのprevious）は表示previousだけに保持する。revokeはidentityを除去、revoke-approved-onlyはapprovedだけ除去しdeniedは保持。既存identityの置換は同じ位置、新identityは末尾、他recordの順を変えない。

lookupは単一decisionと現在digestが一致する場合だけApproved/Denied。違う/不在ならPending{previous,denied_before}。previousは現在decisionの比較資料だけ。Denyまたは別EntryのApproveでdecisionを置換した後は、previousに残る過去digestへ戻しても承認は復活しない。一方、Aの承認decisionを変更せず未承認Bをlookupしただけなら、Aへ戻すと既存のA承認が有効になる（lookupは観測で状態を変えない）。

## 予算 / 失敗
input/output512KiB、depth12/node65536、records最大256。native parserはValue生成前に制限、private wire型→nativeEntry検証→完全canonical出力の有界検査を行う。変更は最大1recordの増加だけ。257件目はLimitで拒否し、他の承認を黙って間引かない。成功後の全Documentを必ず有界encodeしてcanonical膨張を拒否する。root/id/digest/Entry整合等の軽い事前検査後にだけ既存の有界Documentをcloneする。grant/request入力のJSON成功をscreen権限/承認file信頼/起動許可と扱わない。

## 検証 / AC対応
- AC1: native登録の全field/scope/root変更でfingerprint変化、permission順やdefault等の同じcanonical値で一致、Digest文法、instance keyとnative state整合。旧型/hash/date依存root audit。
- AC2: approve/deny同digest/変更後/previous非権限/revoke2種/時計逆行/u64境界、snapshot整合・単一decision・重複/旧shape/全limits・元値保持・compile-fail/read-only・payload-free Debugを手製試験。
- AC3: production trust-only memory例を--trustで10入口目へ、全consumer compiler/clippy/fmt、重要T1taskcheck/cross/fresh final、外部committed10smoke/local task commit。旧consumer未接続と次の直接切替を明記。
