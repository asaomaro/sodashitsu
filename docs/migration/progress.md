# Rust版の進捗

最新の正典は[native要件](../../.aidev/works/20261115-native-sodashitsu/requirements.md)と[計画](../../.aidev/works/20261115-native-sodashitsu/tasks.md)。2026-11-15に初回移行・互換処理を全廃する方針へ変更し、旧移行の親workと旧認証受入workはabandonedとして履歴化した。全製品のRust化は継続する。

| 段階 | 状態 |
|---|---|
| N0a native domain/auth | 認証本体をnative形式へ変更、旧暗号/時刻/Cookie/比較oracleを撤去。認証24試験・外部production smoke・独立最終review通過。旧SessionFile readerもnative coreへ置換し10試験・外部auth+domain smoke・fresh final通過。N0a完了（実IO/サービス固有状態は後続） |
| N0b native protocol/extension | binary frameはnative UUID/strict UTF8へ変更、12試験・外部3入口smoke・fresh final通過。stdout行/ログはnative UTF8/byteへ変更、35試験・外部5入口smoke・fresh final通過。標準Valueの有界JSON coreも8試験・外部6入口smoke・fresh final通過。request/reply/controllerも標準Valueへ切替、native core9/RPC-controller68試験とRust/Node 4種類の隔離peer成功。旧ECMA正規化module/feature/ryu-jsと専用oracleを5764003で撤去、native25試験と全consumer compile成功。無効化状態も78681d1でnative String/current schemaへ切替、Store/controller/隔離peer成功。stateも外部8入口smoke/fresh final通過。恒久的native registration coreをbfe2640に追加し、Node/native argv・主画面/追加view・権限を表現、10試験とcompile-fail2件/全consumer compile/clippy成功。登録coreも外部9入口smoke/fresh final通過。native trust coreも81eb849に追加し、全field/scope/root hash・単一decision・数値時刻・previous非権限、11試験+doc3/全consumer静的検査成功。trustも外部10入口smoke/fresh final通過。3a00961でStore/controller/default Registered launchをnative型へ直接切替、107試験と外部Deny実子停止/負対照/production3入口成功。旧export/feature/implicit commandは解除済み、leaf外部13入口/fresh final通過。1ef065fで未使用旧source6fileと拡張専用fixture6file/generatorを削除、flow/envを手製native試験へ置換。native56試験/compiler/clippy/fmt/taskcheck成功、外部13smoke/fresh final通過。N0b完了。端末/旧tools整理は親T3。正規化撤去も外部7入口smoke/fresh final通過。RPCは外部7入口smoke/fresh final通過。Node/native実行と権限は通常機能として維持 |
| N0c native terminal/検証整理 | 320a510で旧Unicode6/11幅profile/table/kernel hookを削除しnative幅へ統一。Rust8/Python13試験とrelease端末/3scenario probe成功。compact16byte Cell/OwnerReplica維持。幅leafの外部14smoke/fresh final通過。d8fbec4でstate/query/parser/metadataの旧経路とaliasを削除しnative型へ直接接続。current34試験/Cell所有9試験/全consumer compile/clippy、pixel積と画面消去の負対照/復元、T1独立再点検成功。現leafのproduction/外部smoke/fresh finalと未使用旧tools/fixture/hashpatch包括削除は進行中 |
| N1 server/CLI起動 | native schema/auth/persist/HTTP/WSの結線が未完了 |
| N2/N3 PTY/Vue | 実PTY/live端末/保存・再接続/Vue操作の結線が未完了 |
| N4/N5 extensions/services | current package・service routing・workspace/agent/remote等の製品結線が未完了 |
| N6/N7 CLI/TUI/desktop/media | native利用者操作/OS機能/Python結合が未完了 |
| N8 OS/性能/配布 | 正式比較/実機/配布・通常更新が未完了 |

実装済みの有界process/persist、入力/queue/scope、失効通知の所有、端末Cell圧縮の証跡は各過去workとGit履歴にある。旧形式の互換テスト成功を新しい製品の完了と扱わない。正式性能は未測定。稼働環境と実stateは変更していない。
