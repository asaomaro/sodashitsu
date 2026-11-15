# 検証記録: native TLS

## T1
server全42試験（lib8/auth17+6/binary1/runtime6/TLS4）とdoc0成功。current state/accepted save/lease回帰も実行。HTTPS/WSS/Secure/auth/logout失効、CA/hostname/Host-Origin/plaintext負、material/mismatch/key permission/symlink/容量/複数key/非上書き、8handshake満杯/5s timeout/stop2s以内/再起動成功。raw t1-tests.txt。compiler/clippy成功。

新規host検査で数字dotだけの不正IP文字列をDNS名として通す問題を検知。fix-only revert→cargo test rebuiltでexit101（negative-numeric-host.txt）→exact bytes/hash復元→再build試験exit0（t1-positive-host.txt）。他build/reviewerとは重ねていない。
