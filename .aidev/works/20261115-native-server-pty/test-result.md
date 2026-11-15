# 検証記録: native server PTY

## T1
実HTTP create/input/read/Unicode/native queries/resize/idle同期/exit/start/delete、既存同一WSのdynamicstate、同UUID/currentconfig通常restart/明示startの2統合試験成功。server全体48 unique試験成功（lib12/auth17+6/bin1/panes2/runtime6/TLS4）、追加の実HTTP domain保存中disconnect/stop/lease試験1も成功しunion49。clippy全server/terminaltarget成功。

並行writer待合せとstarted取消後の排他、新規PTY callback result cold drop/cold ownerabort、unknown子結果のnamespace保持をprivate実IO unitで確認。output consumer喪失時はio_drained=falseを完全drainとして成功扱いしない。初回誤った期待による2失敗rawはt1-initial-owner-tests.txt、D5で訂正して成功。

WriterGate fail-fastをfix-onlyで戻す負対照、observerのstronglease所有だけをWeakへ変える負対照が再buildでexit101。fixturesは失敗判定前に必ずchild/IO回収。exact bytes/hash復元後に再build正exit0、raw negative-*-current.txt/t1-positive-*-current.txt/ownership-current-restoration.json。observer helper追加前の初回負対照rawも履歴として保持、現在の根拠はcurrent版。実行を他build/編集/reviewerと重ねていない。

## T1独立点検 R1修正
EOFで同期更新を確定せずFINAL_EOFが空白になるmust1件を実子で再現（t1-eof-before-tests.txt）。LiveSession.finish_inputとEOF確定を追加し、healthyな停止中残出力も反映する。fix-only EOF確定guardをrevert→再build101（negative-eof-sync.txt）→exactbytes/hash復元→再build0。eof-restoration.json/t1-positive-eof-sync.txt。fixturesはassert前に停止している。

T1 R2独立再点検ゼロ。EOF修正後lib13+panes3/両crate clippy成功、union server50 unique。T1の重要点検はR1 must1→R2ゼロ、raw/fix-only exact復元を保持。

## T2
境界の追加3試験を含むpanes6成功。認証/Origin/JSON/UUID/program/geometry/chunk/既起動409、失敗非mutation、screen512KiB観測413でpane/Runtime非fault、保存済64slot429と65slot起動拒否/auth未生成/非上書きを確認。union server53 unique。

release --serverでplain基礎とTLS workspace/PTY lifecycleを実証。TLS検証済みclientでcreate→dynamic CLI state→resize→分割して入力したprintfの実行結果行TLS_EXECUTED（入力echoでは一致しない）→stop/start→delete/dynamicstateを確認。全consumer check/clippy/fmt成功。新表面は既存--server内のTLS smokeに結線しconfig15入口を維持。raw t2-*参照。
