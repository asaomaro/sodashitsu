# 点検記録

## タスク点検ログ

T1 R1 独立Terra CHECKok/FINDINGS0。protocol/management/CLI/WS/Hub予約/owner二段/receipt/PTYの差分を状態・権限・lock順・取消の観点で読み取り点検。実行とTS一次照合はroot。

root primaryの追加確認: InputGate並行試験は、cancel開始直後にwriterを解放すると、同期を保持しない実装でも通り得る。writer保持中のcancel完了をbounded channelで検査し、必ずrelease/join後assertする補強をTerraへ依頼。製品の既存不具合ではなく新APIの未公開試験作成中なので全guard変異は追加しない。server/PTY限定実行はこれから。

T1 R2 Terra独立 CHECKok/FINDINGS0。R1後のpanes限定可視性とInputGate試験のwriter保持中cancel未完了/回収後assertという修正差分だけを点検。rootserver-v2で新WS/shell、外側timeout、keys4/manualowner/Local競合/forkの11uniqueもPASS、前runPTYgate1とCLI26を合わせ38unique。不変更CLIは再実行しない。

cross R1 Terra独立 CHECKok/FINDINGS0。T1/T2のflags/target/result/期限/auth/fixtureとdoc境界だけ確認し、Rust全面再点検はしない。positive実shellとguard専用emulatedshellの適用範囲を区別した。
