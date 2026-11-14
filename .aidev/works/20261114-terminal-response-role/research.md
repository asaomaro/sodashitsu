# 調査: 応答所有役割

## 調査の問い
Q1 原典は誰が応答するか。Q2 現query/native/notifyの全queue経路。Q3 既存API/復元/予算への影響。

## 判明した事実
- F1: frozen HEAD 176b20258b2082fa92b70abebc07e08e3023caefのtracked cleanをroot確認、2source hashはresearch-sources.json。Mirror.ts:118でonDataをemitResponseへ流し、:272–295で購読/通知する。PaneTerminal.ts:53–56はonDataを送らずサーバのみ応答する境界を明記し、:72–133にはonData転送が無い。これはTUIの全画像機能互換を証明するものではない。
- F2: 現Sessionはlib.rs:229–260でEventSink/Termを作りmirror queryを有効化、widthだけを選ぶ。EventSink::send_event(:183)はnative PtyWriteをqueue、send_mirror_eventはquery Stateへ転送する。Responses::push(:139)は64KiB/1024件、overflowはsticky。
- F3: query.rs State::event(:116)のCsi/Dcs、osc(:192)の4/10/11/12、notify(:110)が応答を生成する。Osc0/2/7/9はmetadata。Mode2031/Resetは内部追跡。抑止をtakeだけに置くと既にoverflow/formatが起きる。
- F4: owned kernel term/query.rs mirror_csiは既存queryをeventへ通してnative fallbackを遮断し、mode更新/metadataとの兼用イベントもある。native PtyWriteはterm/mod.rsのidentify/device_status/report_mode/report_private_mode/text_area_size_chars等からも生成可能で、EventSink入口の抑止を残す必要がある。EventSinkが他GUIサービスeventを処理しない従来の方針は今回変更しない。
- F5: lib.rs Checkpoint/Session::checkpoint/restore/resetはconfig+initial_context+operations+pending responsesを保持/再生する。Configはpublic structなのでrole field追加は既存literal利用を壊す。constructorを追加しprivate Session/Checkpointでroleを持てば既存APIを維持できる。
- F6: tests/compat.rsは元133×2 projection/metadata/responseと分割入力、元47/92とknown differencesを検査する。queries.rsはnotify/context/poison等を検証する。新しいrole比較は同じfixture入力を使い、所有者projection/metadataと複製を比較できるが、fixtureの変更は不要。

## 影響範囲
facade lib/query、専用role tests、既存smoke terminal example/説明/親台帳。kernel/serde/Node/Vue/Pythonは変更不要。文字幅と役割を独立にする。

## 実現性 / リスク
安全なRustの既存境界だけで対応可能。全metadata eventを捨てる誤り、notify/contextでroleが抜ける誤り、reset/restore時のdefault owner化、native入口漏れが主なリスク。finite journal/累計予算はそのままなのでliveへ接続できない。

## 実装アンカー
- A1: crates/terminal/src/lib.rs ResponseRole新定義、EventSink::{new,send_event,send_mirror_event}、Session::{new,new_with_context,checkpoint,restore,reset}、Checkpoint。既存Configは変更しない。
- A2: crates/terminal/src/query.rs State::{new,event,would_notify,notify,osc,dcs}。metadata分岐を応答branchから分けて維持する。
- A3: crates/terminal/tests/compat.rs run/fixture op処理とqueries.rsの通知/予算testsを参照し、tests/response_role.rsへ同じop意味の新比較を置く。private EventSinkのnative経路はlib.rs unit testで直接検証できる。
- A4: crates/terminal/examples/terminal_smoke.rs（実file確認済み）、scripts/smoke terminal入口、docs/terminal-core.md/親tasksT3。

## 実装時の注意
raw fixtureは一行巨大JSONなのでrgの全文出力を避け、Pythonでkey/数だけ読む。原典照合はroot限定。Roleは途中変更せず、複製の応答queueは初めから空。metadata/Grouped DEC modesの処理を丸ごと握り潰さない。

## designへの申し送り
Owner/Replicaを幅と独立に追加する既定互換constructor案を検討。有限sessionの意味を保ち、将来liveにも再利用できる境界へ閉じる。native入口抑止とcompat queryの早期抑止、checkpoint/reset役割保持の回帰/負対照を必須とする。
