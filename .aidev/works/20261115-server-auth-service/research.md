# 調査: server AuthService

## root一次確認 / 結論
frozen HEAD176b20258b2082fa92b70abebc07e08e3023caefのAuthService.ts全実装、AuthFile.ts、AuthService.test.tsをrootで直読。ASTでclass/const/helperだけを抽出、注入memory storage/制御時計/明示dummy乱数に実Node cryptoを組み合わせた。serverや実stateはimportしない。36scenario/94step、cookie境界38case、scrypt4vectorをtools/compat/auth/oracle.jsonに捕捉し、原典HEAD/clean/hashを記録（source-audit.json）。

## 事実と実装アンカー
- A1: packages/server/src/auth/AuthService.ts:10–19/148–155。tokenとsession idは24random bytesのbase64url、salt16bytesのhex、scrypt32bytesのhex。root実行でNode既定と明示N16384/r8/p1が4vectorすべて一致。
- A2: 同:108–128/196–214/229–274。initializeのlastSeenはDate.parse(value)||now。TTL14日、ちょうどTTL内は有効。verifyはmemory更新のみ、touchは5分以上で保存、pruneはinitializeとissue時。epoch0/無効時刻はnowへfallback。data sessionsの重複はロード時memo last wins、touch時Mapでfirst insertion order/last valueへ集約される。
- A3: 同:131–145/158–194/215–228。resetは直列、rotating中credentialVersion空、既存live session列を捕捉→memory clear→新token保存→通知、finally rotating解除。loginはcrypto前後とissue保存前後にversionを確認。unknown logoutは保存せず通知のみ。saveAuthはsnapshotをPromise列で直列化し失敗後も次書込みを妨げない。
- A4: 同:276–315とtests:93–180。Cookieは最初の一致nameだけ、JS trim、decodeURIComponent失敗でundefined（後の同名は探さない）。+は空白にしない。encodeURIComponentの許容ASCIIはalphanumericと-_.!~*'()。Path=/、HttpOnly、SameSite=Strict、Max-Age1209600、secure時Secure。named Cookieはsoda_session_<name>。
- A5: packages/server/src/persist/AuthFile.ts:30–34。schema1/token nullable/全string字段/sessions array、通常unknown strip。timestamp/hexの意味まではschemaで検査しない。ISO日時はAuthService自身がDate.toISOStringで書く。
- A6: RustCrypto scrypt0.12.0 src/lib.rs:85–145/params.rs:61（published cached archiveとrootでbytes照合）。low-level scrypt出力長は渡すsliceで決まり、Params::new(logN,r,p)。順次ROMix scratch N*r*128bytes、推奨値のdefault log17はNode互換に使わず14を明示する。Rust1.85以上。既存sha2 0.11.1を共有可能。公式: https://docs.rs/scrypt/0.12.0/scrypt/ と https://docs.rs/scrypt/0.12.0/scrypt/struct.Params.html 。webのversion固定関数pageは取得失敗したため該当コードは取得済みarchiveを直読した。
- A7: subtle2.6.1 src/lib.rs:289–329をrootで直読、slice比較は長さ不一致だけ早期、同長は全byteをct_eqで合成する。公式 https://docs.rs/subtle/2.6.1/subtle/trait.ConstantTimeEq.html 。chrono0.4.45のDateTime::from_timestamp_millis/parse_from_rfc3339/to_rfc3339_optsを直読し、標準UTCのmillisecond ISO処理へ使用可能。公式 https://docs.rs/chrono/0.4.45/chrono/struct.DateTime.html 。

## 重要な不確実性と解決方向
原典のsave失敗時はmemoryが既に更新され得る。caller取消で内部仕事を落とすと保存順/versionを壊すため、受理済intentは独立workerが所有する必要がある。slow storage中もverifyは同期memoryで即応し、reset受理は速やかに失効する。Rustのsingle owner actorはsnapshot順と有界保留をまとめられるが、reset失効をworker受信まで遅らせない境界が必要。

Date.parseは非標準/環境依存文字列も受けるためchronoをそのまま同義としない。Nodeが生成したcanonical UTC millis ISOは保ち、それ以外は勝手にnowへ延命せず明示的fail-closed/未対応として扱う選択をdesignで固定する。原典が無効文字列をnow扱いする挙動との差も記録し、ロード失敗でauthを空に初期化しない。

## T1確定
39scenario106step、cookie38、crypto6、timestamp10、AuthFile schema36caseを捕捉しhashを再照合。Node↔明示scrypt(14,8,1)の一致、odd/prefix hexの入力、epoch0/duplicate/restartも追加。subtle/chronoの選択source bytesをcached archiveと照合しSHAをsource-auditへ保持。
