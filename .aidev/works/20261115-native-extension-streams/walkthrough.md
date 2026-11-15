# レビューガイド: native拡張stream

stdoutはUTF8/NDJSONへ直接変更し、BOMを保持、CRLF・長行・復帰をchunk分割に依存させない。上限超過通知のbytesはmax+1の下限として有界にし、既存のpacket byte permitへ収める。

stderrはVec<u16>からStringへ置換し、標準UTF8の未完prefixだけ3byte保留する。4096byteを文字途中で割らず、200行とtailを保持する。controllerもStringの実capacityを数え、8MiB/32件/LRUを維持する。

```mermaid
flowchart LR
  stdout[子stdout] --> line[UTF8行framing]
  line --> permit[有界packetとpermit]
  stderr[子stderr] --> log[UTF8ログとbyte上限]
  log --> retained[controllerのbyte容量とLRU]
  permit --> caller[consumer]
```

lines/logsの公開型と全consumerを同時変更し、旧型のadapterを残さない。processの読み出し・accepted packet・取消・終了所有はそのまま利用する。production memory stream例とCLI line smokeは旧fixtureを使わない。

JSON/config等の旧処理は次leaf。全製品のservice接続と性能は親の未完了事項。
