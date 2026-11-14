# 決定記録

## D1: 実PTYはLinuxの独立境界から採用試験
全体の親T3はterminal state/PTY/OSを含む。無期限liveの資源制御とANSIは引き続き別taskとして残し、独立して検証可能なPTY primitivesを先行する。finite SessionにPTYを直接つながない。ユーザー承認済みのRust化・機能維持・隔離・全task自律方針内の実装順序であり、新たな方針確認は不要。共有OS/process境界のためfull/autonomous。root実装直列、一次照合root、独立点検のみ委譲する。

## D2: Linux atomic CLOEXECと有界async境界
portable-ptyもrootで一次調査し、既存rustix-openpty/rustix/nix/Tokioを採用する。追加cross-platform wrapperのSHELL補完やCLOEXEC後設定を避ける。Linuxのみの実証であり他OSの候補決定ではない。AsyncFd::new deprecatedを実probeで検出し、private OwnedFdでregisterのunsafe契約を守る。新IO/supervisor境界と所有状態があるためarchitectureを実施する。

## D3: test-only所有核と通常task分割
OS/FD/unsafeをtest-onlyで先行点検し、T2で有界IOと公開handleを共同activateする。小〜中規模で共同検証できるためsubtask層は増やさない。T1/T2の状態/所有/安全はtaskcheck、test/smokeのT3と文書/実行だけのT4はAGENTSに従いcross/final。T5はtest/review工程で消化しcoding承認時の未チェックを許容する。

## D4: 終了時のdescriptor解放と所有失効の区別
T2の公開handleがmaster Arcを保持し続けないよう、private mutexのOptionに置いた登録済OwnedFdをsupervisorのreport前とControls Dropで解放する。descriptor内を交換せずAsyncFd全体をdropするためregisterの不変条件を維持する。geometry ioctlは同じlock内で完了し、新操作はclosedで拒否する。GroupGuardはHeld/Lost/Disarmedを区別し、最終signal後のdisarmとownership喪失を混同しない。対象は元T2アンカー内でunplanned lookup無し。

## D5: spawn後の登録失敗窓を避けるstd Child所有
rootがexact Tokio process/unix/mod.rs build_childを追加直読し、std Child生成後のpidfd/signal登録でErrとなり得ることを確認した。現在のGuard生成前にこの窓を置かないため、IO/signal登録を全て先に済ませてからstd Command::spawnを最後のfallible操作とする。supervisorは事前SIGCHLD購読とstd Child.try_waitを最終group signal後にだけ使う。期限/Drop時に未回収なら、同じ購読とChildを非blocking回収taskへ移す。新signalは行わず、ownership失効ならIDを再操作しない。runtime寿命のcaller前提は変わらない。registry process/unix/mod.rsの追加探索をunplanned_lookups=1へ記録する。

## D6: raw証跡のcheckout/差分検査
staged diff --checkで実行rawの末尾空行を検出したため、rawを書き換えず現work限定の.gitattributesでJSON/probes/positive/t2-tests-r出力を保全する。支持fileがT2アンカー外のためunplanned_lookupsはD5と合わせ2を記録する。raw属性だけの追加はcross/finalで確認する。

## D7: extension-host側の同型spawn境界は別workで継続
rootのTokio一次読解で判明したstd Child生成後のdriver登録Err窓は、既存extension-host/src/process/linux.rsにも同型のTokio spawn→Guard作成がある。PTYでの修正をそのまま同ファイルへ混ぜず、次の独立workで所有とpipe登録失敗を検査/修正する。親T4は未完了であり、今回のLinux採用で隠さない。

## D8: registryの出所はcache archiveで検証
現在のCargo展開には.cargo-checksum.jsonが無かったため、追加探索でcache .crate archive SHA256=locked package checksum、選択source/manifest bytes=archive内published bytesをrootで照合した（t4-source-audit.json）。Codingアンカーの不足による追加探索としてunplanned_lookupsはD5/D6と合わせ3。原典HEAD/clean/2hash、既存terminal/kernel/fixture不変も確認した。
