# 検証記録: native TLS

## T1
T1時点のdefault server24試験（lib7/auth_values6/binary1/runtime6/TLS4）とdoc0成功。feature必須auth_lifecycle17件はT3で明示実行して成功。current state/accepted save/lease回帰も実行。HTTPS/WSS/Secure/auth/logout失効、CA/hostname/Host-Origin/plaintext負、material/mismatch/key permission/symlink/容量/複数key/非上書き、8handshake満杯/5s timeout/stop2s以内/再起動成功。raw t1-tests.txt。compiler/clippy成功。

新規host検査で数字dotだけの不正IP文字列をDNS名として通す問題を検知。fix-only revert→cargo test rebuiltでexit101（negative-numeric-host.txt）→exact bytes/hash復元→再build試験exit0（t1-positive-host.txt）。他build/reviewerとは重ねていない。

## T2
両current CLIの入力試験6件（sodactl5/server1）、debug実process TLS script成功。明示CAでlogin/session/state/logout/WSS失効、CA未指定/別CA/hostname不一致を拒否、malformed/超過/symlink CA拒否、HTTPへのCA不適用、不正keyでcurrent状態非上書き、通常restart、停滞TLSを含むSIGTERMを確認。proxyは所有した非listen socketを明示しNO_PROXYは空。clippy両crate全target成功。T2 rawを参照。

## T3のsmoke配置
既存--server入口内でplainとTLSの両release scriptを実行するためconfigは15入口のまま。新表面を未起動にせず、独立CA/portのみで確認する。bindは0.0.0.0、通信試験は所有loopbackへ接続。実LAN環境は親OS/実機段階で別途検証する。

## T3
release --serverがplain/TLS両方成功。全consumer all-features/all-targets check/clippy/fmt成功。CLI全12件成功、default443/IPv6/明示Host正負のunit1件追加成功。server union42（lib7+default443unit1/auth_lifecycle17/auth_values6/binary1/runtime6/TLS4）、CLI12の計54 unique試験（既存source変更のない全体の二重実行なし）、実process debug/release成功。raw t3-*参照。

## 計数の訂正
T1の初稿はdefault実行でfeature必須auth_lifecycleも走ると誤って数えた。rawでは0件だったため、T3で--features test-support --test auth_lifecycleを実行して17件成功を確認した。rawは改変せず保存。最終unique数はserver42/CLI12=54。
