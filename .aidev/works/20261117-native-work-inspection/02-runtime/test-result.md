# runtime検証（進行中）

## T1
- `cargo test -p sodashitsu-server --lib inspection`:6 unique pass（t1-positive.log）、fmt pass。actual AuthService/Source/StateFilesの別owner/runtime/失効/停止/PJ ABA/無関係publication、非更新owner照合の実memo時刻/expiry/logout/reset/accepted shutdownを確認。
- t1-negative.log:6 logical guard negativesはactual compile/named FAILED/exact bytes+SHA復元。owner一致、PJ binding gate、非更新、expiry、closing、個別owner照合。filtered/repeated実行は6へ重複加算しない。fixtureの認証はactorの実initialize/token/loginで作り、架空grantや実資格情報は使わない。bridgeが非Deserializeであることはprivate field/実constructor/serde未実装の直接読解で確認し、private module visibilityのエラーをcompile-fail証明として数えない。
- T2 owner/cache/IO、T3 actualHTTP/startstop、外部smoke/cross/fresh final/served Vueは未実施。
