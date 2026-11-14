# 点検記録

requirements R1: CHECK ok/FINDINGS0。
design R1: nit1（HexColorの入力7byte/内部6byteを区別）。CLI report後に修正、機能指摘無し。

architecture R1: CHECK ok/FINDINGS0。

tasks R1: CHECK ok/FINDINGS0。coverage6/6/gaps0。T1はfixture/docとしてcross/final、source再採取はrootのみ。

T2 root検証: 24terminal tests/clippy成功、3fix-only負対照は対象runtime assertionで失敗しexact bytes/hash復旧（t2-negative-controls.json/raw logs）。独立no_std+ansi最小依存projectもcheck成功。DCSのUTF8 continuation0x9cをSTと誤認しないopt-inを含む。追加license commentは負対照復旧後の監査記録で、後続native意味は変えていない。

T2 R1: CHECK ok/FINDINGS0。default/cfg/raw controls/UTF8/固定params/資源を独立点検し通過。

T3 root検証: terminal29tests/clippy成功。convertEolのLF/RISと重複2031の3fix-only負対照・exact bytes復旧を保存。source133/path50全byte再採取、元92不変。独立委譲前にSODASHITSUのscope先頭を新event/queryへ自己校正（CLI start後の文書変更だが指摘修正ではない）。

T3 R1: should1、identifier-only OSC2/7がmetadataイベントを通らない。root原典実行でtitle空/cwd nullを確認、CLI記録後に空bodyも経路へ通す修正と回帰testを行う。osc-empty-proof.json参照。

T3 R2: CHECK ok/FINDINGS0。空body OSCを含むrouting/termination/consumer/defaultの不変条件を再確認して通過。
