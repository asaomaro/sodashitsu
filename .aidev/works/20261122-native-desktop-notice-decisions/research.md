# 事前調査 · デスクトップ通知の判断を共有する

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/noticeFeed.ts::shared` と `consider` は、同じ待機の先送りと対応済みの判断を保持する。先送りは受信一覧に残して再度バナーを出さず、対応済みの通知を受信一覧から取り除く。
- 現行Rustプロトコルは `crates/protocol/src/notifications.rs` で判断のrevisionとworkspace/pane/run/noticeのID、待機中の状態を通知する。保存の解析に使う `Record::parse` で各レコードの形と上限を照合できる。
- 現行Vueの `web/src/notifications.ts::publish` は、liveと共有判断を両方読んだ後に表示し、同じ4つのIDで照合する。未判断は待機へ、先送りは先送りへ、対応済みはどちらにも置かない。ソケット切断は表示を消去する。 [現行デスクトップの要件](requirements.md)
- 現行デスクトップの `notices.rs` は単一ローカル管理WSの所有、独立したwatch ID、live revisionの制限、画面消去の確認を持つ。共有判断の購読を同じ接続に追加して、2種類の最新状態が揃った場合にだけ表示できる。
