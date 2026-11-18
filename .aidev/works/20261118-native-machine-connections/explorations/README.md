# 調査用の最小実験
製品code/合格testではなくSSH/Unix API実現性の一次確認。Rootがprivate HOME/cwd/PATH/key/known_hosts/portで実行した。結果はwork直下の*-feasibility.log。

- ssh_probe.py: Paramiko4.0.0（test toolのみ）と/usr/bin/sshを使用。Python依存はtool site/venvから明示し、fixture自身のHOME/PATH/cwdをprivateへ変更する。実ユーザーのSSH config/key/agentは読まない。
- unix-probe: Rust1.100/Tokio1.54.1のoffline build。private HOME/TMPDIR/CARGO_TARGET_DIRを使い、CARGO_HOME/RUSTUP_HOMEだけtool cacheを明示。上位workspaceへ含めない。
- actual別UID processはこの実験の範囲外。sudo非対話権限無し、user namespaceのUID0は外側の同UIDへmapされる。これらを別OS利用者拒否の成功として数えない。
