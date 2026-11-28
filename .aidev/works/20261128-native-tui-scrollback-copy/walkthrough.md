# レビューガイド: 通常TUIの履歴閲覧・選択・コピー

## 変更概要

ローカルまたは登録SSH先の通常端末で履歴を開き、検索・選択した文字を手元へコピーして、同じ現在runへの入力へ戻る。VueとRustは現行の必須行フィールド `wide_wrap_pad` を同時に採用し、旧形式の互換処理は加えていない。

## 重要ポイント

- 行の識別には投影の不透明なRowKeyを使う。選択は途中行を含むkeyで検証し、検索・抽出は予算内で処理する。全角折返しの空きだけを除き、実空白と結合文字を保持する。[モデル](../../../crates/tui/src/scrollback.rs:218)
- 文字・画像・カーソル・マウスhit・レールは同じVisibleBodyから算出する。通常画面で履歴がある場合だけレールの列を確保する。[共通本文](../../../crates/tui/src/screen.rs:179)
- Decoderの物理read順序とSGR先頭epochをInteractiveからViewerまで保持する。機器・WS世代・scope・Target・bufferと描画世代が違う入力や選択を持ち越さない。[入力](../../../crates/tui/src/interactive.rs:236)
- 閲覧を閉じただけでは通常入力を再開しない。最新描画と現在のACKがそろった新しいframeを公開してから、残っている旧入力を隔離して復帰する。同じsequenceのACKは仕様に沿って再利用できる。[frame公開](../../../crates/tui/src/view/tab.rs:1875) [復帰](../../../crates/tui/src/view/tab.rs:2952)
- コピーの受付直前にowner・frame・選択proofを再検査する。受付後のOSC送信はcaller取消で失わず、未送信・送信済み・結果不明を区別し、送信writerと端末復元を直列化する。[コピー受付](../../../crates/tui/src/view/tab.rs:1674) [端末復元](../../../crates/tui/src/tty.rs:956)

## 処理フロー

```mermaid
flowchart LR
  live[現在入力] -->|Ctrl+B 左角括弧 / wheel| browse[履歴閲覧]
  browse --> select[検索・範囲選択]
  select -->|y / Enter| proof[owner・frame・proof確認]
  proof --> osc[受付済OSC送信]
  osc --> returning[復帰待ち]
  browse -->|q| returning
  returning --> frame[最新描画・現在ACK]
  frame --> quarantine[旧TTY入力の隔離]
  quarantine --> live
```

## 検証と残る範囲

295件を重複なく計数し、実Kitty・実OpenSSH・実clipboard・実PTYで一連の操作を確認した。全角padと早期入力復帰の2変異に加え、タスク点検の3修正をreleaseの該当fixtureで検出した。開発時のカーソル減算はreleaseで不検出の理由を記録し、同じ実コード式をchecked-overflowで対照した。[検証記録](test-result.md)

LinuxKittyの観測範囲を受け入れる。他OS・VTE・OS clipboard helper等は親の残範囲とし、全端末での保存成功や新ACK停止を主張しない。私設ptrace helperは試験専用で、製品の実行経路に入らない。
