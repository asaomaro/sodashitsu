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

T4 root検証: terminal35tests/clippy成功。旧92query5残差ゼロ、追加query/metadata API/50pathのgold一致、context/notify/partial checkpoint/Arc/admission/Poisonedを確認。mode66/CSIとINDのC1中断/context replayの4fix-only負対照は対象runtime assertionで失敗・exact bytes/hash復旧。t4-dependencies.jsonにurl lock graphを記録しpackage単体MSRVと区別した。

T4 R1: should1（radix prefix後+をRust from_str_radixが受理）。root原典実測で0x+1/0o+1/0b+1無応答、decimal+2有効を確認。CLI記録後に数字部を厳密化し、正当な符号/exponentを維持する修正へ。radix-plus-proof.json参照。

T4 R2: CHECK ok/FINDINGS0。radix/decimal変換と応答不変条件を含め再点検して通過。public API結線/35tests/clippy/原典再採取を受入。

T5 R1 should1: followupが比較前に双方restoreしてliveとのhidden state差を消していた。CLI記録後、gold projection比較の後にlive/split/restoredへ直接追加入力するよう変更。restoreのappearance subscription喪失を一時注入しold test成功/new test対象runtime失敗を確認、production/testをexact bytes復旧。

T5 R2: CHECK ok/FINDINGS0。live/split/restoredへの直接追加入力とquery/context/metadataの不変条件を独立再点検して通過。
