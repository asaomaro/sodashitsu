# 検証記録

## T1
- native registration10試験とcompile-fail doc2試験成功。t1-registration-tests.txt/t1-registration-doc-tests.txt。未検証値のDeserializeと借用getterの変更がcompile不可。
- workspace全feature全target compiler/host clippy -D warnings成功（t1-workspace-check.txt/t1-clippy.txt）。
- coding初回library compileでserde derive feature不足、試験compileで余計なjson macro構文があり修正。生出力t1-initial-compile.txt/t1-initial-test-compile.txt。
- default膨張用fixtureが当初output64KiB内で失敗し、fixtureにargsを足してraw input<64KiB、個別Entry全valid、expanded doc>64KiBの前提を明示して成功。生出力t1-default-fixture-tests.txt。production bug修正ではなく新規試験入力の修正。
- 旧config/approval/launchの全consumer切替は別work。新coreは旧型/readerへ委譲せず、bridge/aliasなし。

## T2
全consumer compiler/host clippy -D warnings/fmtとregistration-only production release起動成功（t2-*.txt）。新core旧型/reader/bridge依存なしのroot audit成功。通常Scope enumだけを共有しIO/起動は実行しない。
