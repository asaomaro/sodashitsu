# 決定記録

## D1: 実PTYはLinuxの独立境界から採用試験
全体の親T3はterminal state/PTY/OSを含む。無期限liveの資源制御とANSIは引き続き別taskとして残し、独立して検証可能なPTY primitivesを先行する。finite SessionにPTYを直接つながない。ユーザー承認済みのRust化・機能維持・隔離・全task自律方針内の実装順序であり、新たな方針確認は不要。共有OS/process境界のためfull/autonomous。root実装直列、一次照合root、独立点検のみ委譲する。

## D2: Linux atomic CLOEXECと有界async境界
portable-ptyもrootで一次調査し、既存rustix-openpty/rustix/nix/Tokioを採用する。追加cross-platform wrapperのSHELL補完やCLOEXEC後設定を避ける。Linuxのみの実証であり他OSの候補決定ではない。AsyncFd::new deprecatedを実probeで検出し、private OwnedFdでregisterのunsafe契約を守る。新IO/supervisor境界と所有状態があるためarchitectureを実施する。

## D3: test-only所有核と通常task分割
OS/FD/unsafeをtest-onlyで先行点検し、T2で有界IOと公開handleを共同activateする。小〜中規模で共同検証できるためsubtask層は増やさない。T1/T2の状態/所有/安全はtaskcheck、test/smokeのT3と文書/実行だけのT4はAGENTSに従いcross/final。T5はtest/review工程で消化しcoding承認時の未チェックを許容する。
