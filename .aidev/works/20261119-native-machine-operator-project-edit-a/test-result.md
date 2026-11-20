# 検証 — 操作元から接続先の既存ファイルを編集する

## T1 ペイン内通信

Rustのプロトコル46件、workspace-files 47件が通過した。最悪エスケープの512 KiB本文と1024バイトの相対位置を、保存の要求と編集読み取りの応答で往復した。通常行の予算、余分・重複欄、別の位置・票、本文と異なる版、保存の受付結果としての未使用票を拒否した。サーバーとsodactlのビルド照合も通過した。

## T2 既存の回線上の編集リレー

起動・リレーのRust試験12件が通過した。AとBの実プロセス間で、同じ担当ペインからBの票を取得した。送信ゲートの前で期限切れを起こすとAは未送信を返し、Bの票は未使用で元の本文を保った。同じ有効な票でBの受付応答だけを保留するとAは送信後の未確認を返し、同じrealmの別チャネルから保存済みの効果と版を確認できた。Bの本文が置き換わり、Aの同じ相対位置にあるファイルは元の本文を保った。

## T3 実ペインのソケット

実際に起動したペインを使うRust試験10件が通過した。通常ペインからは編集3操作すべてを認証段階で拒否した。担当ペインでBの512 KiBを最大エスケープのまま受信し、不正な保存文書を拒否した。同じ票で空本文を受け付け、照会で空本文の版と保存済みを得た。Aの同じファイルは変わらず、runの停止後は編集状態の照会を認証段階で拒否した。既存の読み取り・一覧・検索・追加指示を含む。

## T4 sodactl

sodactlの66件が通過した。標準入力を接続前に検査し、空本文、512 KiB、CRLFとUTF-8を保持した。上限超過、非UTF-8、NUL、重複オプションを拒否した。実Unixソケットで認証拒否時は本文を送らず、本文送信後の明示的な競合は `conflict` として返し、本文送信後に応答なく閉じると `outcome_unknown` を返した。通常readの引数形式を維持する。

## T5 実OpenSSHと配布CLIの結合

隔離したA/B、システムOpenSSH、同梱sodactl、実PTYを使用した。RustとNode.jsの拡張から各2件の担当を起動し、4ペインで最大512 KiBのUTF-8・CRLFを読み取り、版と本文を検証し、Bだけに書き込んだ。違う版に対する明示拒否の後に元の正しい票を使い、受付と保存済みの版を分けて確認した。読取り後にBのファイルを差し替えた場合、結果は `file_changed` と効果なしで、外部変更を保った。読取りと一覧で2枠を占有すると編集用読取りもbusyになった。停止後と回線切断後の拒否、既存読取り4件・一覧8件・検索8件も通過した。

## 配布用ビルド R1

隔離した作業ツリーのコミット `3536f87` と専用HOMEでRust延べ240件、Node.js SDK 14件、実プロセス結合4種が通過した。Rustはスモーク本体の231件と、`json` featureを明示した同じコミットのペインプロトコル9件。スモーク本体のプロトコル起動ではfeature省略により0件だったため、補足の実行記録を確認した。恒久のスモーク設定52件はバイト単位で復元し、検証に使ったツリーに追跡差分はない。 [スモーク生ログ](external-machine-operator-project-edit-a-r1.log) [実行証跡](external-machine-operator-project-edit-a-r1.json) [プロトコル試験](external-protocol-r1.log)

- AC1 実PTYの担当だけが編集できる。通常ペインと停止後の拒否、通常の読み取り・一覧・検索を確認した。
- AC2 4ペインで最大512 KiB、UTF-8とCRLF、空本文、古い版と物理変更、票・位置の不一致を確認した。
- AC3 実Unixソケットと実OpenSSHを使い、既存の2枠との共有、別の入口の拒否と実接続の回収を確認した。
- AC4 送信前の拒否、Bの受付後の応答喪失、同じ票の状態と確定版、明示的な競合をそれぞれ確認した。
- AC5 実RustとNode.js拡張の4件の担当からBを書き換え、Aの同じ相対位置の内容が残ることを確認した。

```text
smoke: pass (exit 0)
```

## 最終独立レビュー R1 の修正

実ペインのUnixソケットで、A側のリレーを物理DATAの前に止めた。保存は明示的な `unavailable` を返し、Bのファイルは変わらなかった。ソケットが終了した後もRelayが同時枠を保持し、未送信のチャネルを回収するまで二件枠が増えないことを確認した。Bの受理後に同じAペインを停止した試験では、ソケットは `outcome_unknown` を返し、Bは受理済みの本文を保存した。Aの停止後は照会を拒否した。

開設待ちから未送信を返す分岐を一時的に外すと、同じ実ペイン試験で以下のとおり不明を返して失敗した。変更を復元してバイト単位で一致を確認した。

```text
thread 'runtime::machines::scope::tests::machine_launch::actual_operator_edit_relay_tracks_unsent_and_lost_save_replies' (237047) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1695:9:
assertion `left == right` failed: a pending SSH channel with no DATA must be a known refusal
  left: Some(Rejected(OutcomeUnknown))
 right: Some(Rejected(Unavailable))
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 804 filtered out; finished in 10.08s
```

### 配布用ビルド R2

修正済みのコミット `8d93751` を別の作業ツリーと専用HOMEで検証した。Rust延べ240件、Node.js SDK 14件、実プロセス結合4種が通過した。恒久のスモーク設定52件を復元し、検証ツリーに追跡差分が残っていない。実OpenSSHの試験でBの元アプリ閉鎖後の編集用読み取りも拒否した。 [スモーク生ログ](external-machine-operator-project-edit-a-r2.log) [実行証跡](external-machine-operator-project-edit-a-r2.json)

```text
smoke: pass (exit 0)
```

## 最終独立レビュー R2 の修正

実Muxで開設コマンドを確認した後、専用チャネルの受理応答を保留した。保存が先に期限切れになる場合と、リンク故障を先に起こす場合の両方で、RelayはDATA未送信を返した。テスト用I/Oの最終解放を止めると保存枠を取得できず、物理I/Oを回収してから枠を再取得できた。既存の実ペイン試験も同じ実行で通過した。

期限切れを通知した後の開設失敗で、回線終結までの待機を外した負対照は次のとおり失敗した。変更は復元し、バイト単位で一致を確認した。

```text
thread 'runtime::machines::scope::tests::machine_launch::actual_operator_edit_relay_tracks_unsent_and_lost_save_replies' (288482) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1866:9:
an accepted OPEN still owns the save lease while the physical link is joining
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 804 filtered out; finished in 0.51s
```

### 配布用ビルド R3

修正後の切り離したコミット `c2a683d` と専用HOMEで、Rust延べ242件、Node.js SDK 14件、実プロセス結合4種が通過した。ペイン内の未送信・未確認、開設失敗時に物理I/Oを回収するまでの枠、A/Bの実OpenSSH編集、通常Web保存の回帰を含む。恒久のスモーク設定52件は復元済みで、隔離ツリーに追跡差分はない。 [生ログ](external-machine-operator-project-edit-a-r3.log) [証跡](external-machine-operator-project-edit-a-r3.json)

```text
smoke: pass (exit 0)
```
