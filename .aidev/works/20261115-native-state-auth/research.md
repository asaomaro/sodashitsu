# 調査: native認証状態

## root確認
server/authは他crateから使われておらず、consumerは同crateのtestsだけ（rgで確認）。AuthDataはschema1/token salt/hash/ISO文字列、cryptoはNode条件のscrypt、CookieはJS trim/URIを実装している。worker/model/stateの旧日時/文字列hash依存を同時更新でき、一時互換APIは不要。source trace/captureはtools/compat/authとtests/auth_service.rs/commonにある。

## 根拠と判断材料
- A1: auth/data.rs:9–39。typed privateAuthDataを保ちつつwireをcurrent nativeに変更可能。to_json/parseの4MiB/4096件とredacted Debugは通常機能。
- A2: auth/crypto.rs:16–118。scrypt/hex prefix/CryptoPoolはNode形式再現のためで、生成bearerには不要。OWASP Session Management「Server-Side Session Token Storage」をrootが直読し、CSPRNG・one-way verifier・定時間比較、random verifierへのfast hash利用を確認した。 https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html#server-side-session-token-storage 。passwordは扱わず256bit生成secretのみとする。
- A3: auth/worker.rs/state.rs/model.rs。epoch0/ISO/prune/touch/文字列hash/generationのconsumerを直接更新する。revocation lease/Receiver所有fenceとaccepted intentは互換機構ではなく通常安全機能なので保持する。
- A4: auth/cookies.rs。現行secretをcanonical43文字に固定すればURI codec/Unicode trimは不要。HTTP CookieのASCII OWSと同名重複拒否だけで処理できる。
- A5: uuid1.29.2 cached manifestはRust1.89+、builder.rs:534のBuilder::from_random_bytesはRFC variant/v4 bitsを付ける。16CSPRNG bytesから生成し、serdeでUUIDを扱える（root直読）。既存getrandom/sha2/subtle/base64を再利用し、scrypt/chronoと不要transitive depsを削除可能。

## 分割と残課題
このleafはauth約20fileと専用fixture削除だけ。domain SessionFileは別leaf。native primitive/actor/consumerを同時に置換してcompile可能な単位にし、旧adapterを一時的に残さない。Node oracleの一致を検証しない。普通のmissing state初期化、native再起動、失効/保存失敗/取消の試験を維持する。
