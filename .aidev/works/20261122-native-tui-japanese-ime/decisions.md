# 決定記録 · Linux端末の日本語IME入力

既存のPTY入力を、実際のVTE 0.76.0とFcitx5/Mozcで検証する。物理キーに相当するXTestと隔離D-Bus、VTEの確定通知、通常管理WS、実PTYを使う。IMEは外側の端末の機能で、Sodashitsuに新しいGUI依存を追加しない。

GTKの初回描画と端末のモード応答に加え、D-BusでVTEからの `FocusIn` を観測してからIMEを有効にする。これにより初回のキーがペインに届いた時点と、IMEが現行ウィンドウを入力先にした時点の違いを取り扱う。
