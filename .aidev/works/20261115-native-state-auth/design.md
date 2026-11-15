# 仕様: native認証状態

## 方針 / 根拠
research A1–A5に従いauth値/actor/consumerを同時に置換する。旧API alias/format判別/transformを残さない。通常の安全所有はそのまま使う。

## native wire
AuthDataはschema_version整数1、credential、sessionsを必須にする。credentialはtagged enum {state:uninitialized} または {state:active,record:{generation:UUID,verifier:[u8;32],issued_ms:u64}}。sessionは{verifier:[u8;32],issued_ms:u64,last_used_ms:u64}。全object deny_unknown_fields、unknown version/重複session verifier/nil generation/不正型は拒否。4MiB/4096sessionsの上限を維持。nullable/missing旧field・文字列日時・float schema番号を受理しない。native to_json/parseだけを提供、Debugは秘密をredact。

## secretと世代
Secretは32bytesのcanonical base64url no padding（43ASCII）。from_bytesとparseだけを提供し、parseはdecode長32/re-encode一致を検査する。raw入力をuncheckedに保持する旧new(String)を削除する。verifierはSHA-256(secretのcanonical UTF8 bytes)の32byte配列、subtle定時間比較。CSPRNGはgetrandom。credential generationは16random bytesからUuid v4、保存して再起動でも同じ世代を保持。credential_versionはOption<Uuid>、blocked/missingはNone。scrypt/salt/hex-prefix/CryptoPool/blocking jobs/chrono/ISO helperを削除する。

## actor更新
Environmentの時刻をu64 epoch ms、TestEnvironmentも同じ型とする。memo key/live mappingはverifier配列、世代比較はUuid。token生成/hashは同期の軽い処理、awaitはstorageだけ。epoch0をnowに置換せず実時刻として扱い、expiry/touch差分はsaturating_subでoverflowを防ぐ。重複記録はparseで拒否し、touch時の旧Map last-wins集約を削除する。

32accepted intent/保存FIFO/同critical sectionのsnapshot/Operation Pending/queue上限/失効lease/Receiver closing fenceは維持。resetは受理時に失効、失敗latchは成功resetでだけ解除。Logoutは保存失敗/途中取消でも通知。runtime終了/first poll前/queued/active dropで通知する。新規token/sessionはnative dataの成功save後に返す。secret固定長とsession上限でlive memoryを制限し、raw巨大IDを扱う旧分岐を削除する。

## Cookie
namespaceはsoda_rust_session、namedは同prefixにcurrent session名を付ける。nameはASCII HTTP token/128byte、named部はASCII英数字._-/64byte。headerは16KiB以下、ASCII space/tabだけOWSとして除去。最初の一致値を見つけても同名重複があれば拒否、値はSecret::parseのみ。percent decode/Unicode trim/旧namespace受理なし。buildは43ASCIIを直接入れ、Path=/; HttpOnly; SameSite=Strict; Max-Age=1209600、TLSでSecure。clearはMax-Age=0。

## consumer/検証基盤
auth_service旧source traceを削除、tests/commonのreplayを削除。auth_valuesをnative schema/secret/Cookie/hashの正負試験へ置換。lifecycleはnativeデータ/時刻/型へ直接変更し、旧形式救済/巨大rawID/暗号pool試験を除去、失効/取消/保存順/上限/runtime試験を保持する。tools/compat/auth/capture.mjs/oracle.jsonを削除。過去workの記録は履歴として保持し、現行codeから参照しない。

## 依存 / 導線
uuid1.29.2/serdeを追加、scrypt/chronoとunused transitive packagesをlockから除去。server default空/auth opt-inを維持。production feature authだけで動くrelease example auth_smokeを追加し、fresh state/login/Cookie/native再初期化/reset/保存/失効を実行する。実state/file/networkを使わずmemory storage。プロジェクトsmokeの現行受入はnative authから再構成し、旧golden一致を実行しない。後続cleanupでnative domain/protocol/terminal smokeを追加する。

## AC対応
- AC1: 旧symbol/field/Nodeoracle参照の不在audit、current schema正負/old shape拒否、不要依存削除。
- AC2: 256bit/CSPRNG/canonical secret/verifier-only/UUID世代、login/verify/TTL/touch/prune/native再起動とCookie正負。
- AC3: 既存安全所有試験をnative化しqueued/active/Logout/failed latch/runtime/未poll/queue/snapshotを点検。修正が生じたらfix-only負対照/exact復旧を行う。
- AC4: 適切なscoped/workspace静的/default/release、外部committed native smoke、cross/fresh final、local commit、親T1の部分進捗と次domain cleanupへ継続。

## 構造
crypto非同期componentを除去しtyped wire/世代の境界が変わるためarchitectureを実施する。
