# 判断記録 · RustによるPython音声ワーカーの所有

- 合成のPython、辞書・モデル・COREの役割は固定版のまま使う。RustでCLI、ワーカーへの入出力と終了を担当する。 [調査](research.md)
- Linuxで実COREを使って合成と回収を先に確認する。音声の出力先、デスクトップ画面、通常管理接続、他OS、複数COREの選択はT10.04の後続作業とする。 [要件](requirements.md)
- Linuxのプロセス群所有はサーバーにあるChildGroupを使う。標準入力のリースと正常終了を分け、通常時はPython自身に推論子を終了させる。 [設計](design.md)
