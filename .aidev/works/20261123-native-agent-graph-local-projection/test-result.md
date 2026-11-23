# 検証 · ローカルグラフ用のペイン読取り

製品候補 `1d8a10fa` の配布用 `soda`（SHA-256 `4dd1f2e8c87b410e8178ca10d43aa2af0ec73286111a1717a6e220b051a3cd08`）を固定した。検証用作業ツリーは `aa0fe98c`。

- AC1。作業先・タブ・ペインの完全UUIDを現行の構成と照合し、保存順のまま出ることを複数の実PTYで確認した。最大64ペインがすべて結果に入り、通常構成に65件目を追加できないことを確認した。アプリの行は端末を参照せず、runと報告はnull。Claudeの実ペイン報告で、子件数の未取得、1件、確定0件を順に取得した。
- AC2。未認証のWS、現行のSSH端末actor、対象の指定を拒否した。応答の出力直前に通常WSの資格を失効させ、取り込んだ観測が送られないことを確認した。明示停止後はrunをnullで返し、通常再開で別のrunを返した。
- AC3。実PTYと実管理WSのRust 5試験、配布サーバーに対する外部 `aidev smoke` 2コマンドが通過した。

[サーバー試験](evidence/server.log.gz) [配布サーバーの試験](evidence/fixed-aidev.log.gz) [管理WSの利用手順](../../../docs/server-runtime.md#current-httpwebsocket)
