# 調査: 新規利用向けの再構成

## 利用者指示と現状
2026-11-15に初回引継ぎ/互換処理を全廃する明示指示。現在のtreeには稼働Node processを引き継ぐ実装は無いが、旧保存形式とJS/xterm挙動を再現する処理がある。以下はrootが現codeを直読した棚卸し。元repo/稼働環境は不変更。

| 起点 | 現在の処理 | 処置 |
|---|---|---|
| crates/domain/src/{lib,schema,scalars}.rs | 旧SessionFile/Zodのrequired/default/catch/緩いID/JS数値を再現 | 全撤去しUUID付きnative typed domainへ置換 |
| crates/server/src/auth/{data,crypto,cookies,worker}.rs | Node auth shape/ISO epoch0/hex prefix/scrypt parameter/JS URI trimを再現 | native保存・数値時刻・固定bearer tokenへ一本化 |
| crates/protocol/src/{raw_json,json_values/*}.rs | UTF16/lone surrogate/ECMA数値/JSON.stringify順・fallback | standard UTF8/serde JSONへ置換、予算は保持 |
| extension-host config/approval/state/request/reply/ports | 上記UTF16依存、locale時刻、raw command Legacy adapter | native typed schema/epoch ms/explicit JSまたはnative entryへ置換 |
| terminal WidthProfile/widths/query、owned kernel compatibility_* | xterm6/11幅、仮想cursor/non-reflow等の再現 | Native alacritty/vteの単一仕様へ。compact Cell16bytesと安全所有は保持 |
| protocol decode_text | Node TextDecoder風BOM/lossy処理 | native frameのUUID/UTF8検証へ |
| tools/compat、旧oracle/smoke入口 | 旧実装との一致を要求 | 参照を解除して削除、nativeの正負/結合試験へ |
| persist/process/PTY/actor所有 | 有界IO/取消・失効・FD/子回収 | 通常機能として保持。初回移行のflag/nonce/旧lock解釈は除去 |

`Legacy`という名前だけで一括削除しない。正常な状態の世代交代やVT/UTF8処理も含まれるため、原典を再現する分岐/adapter/fixture依存を具体的に除去する。Nodeは通常JS拡張の実行エンジンとして残る。新規stateの初期作成・native現行設定の既定値は通常製品動作であり移行処理ではない。

## native認証の根拠
[OWASP Session Management](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html#server-side-session-token-storage)は、CSPRNGの十分なentropy、hashのみの保存、定時間比較を説明し、高entropyのrandom verifierにはpassword KDFが不要としている（root直読）。本製品のtokenは利用者passwordではなく生成したbearer secretなので、32random bytes/256bitとSHA-256 verifierを採用できる。Node由来scrypt/salt/hex prefix互換と重いblocking poolを不要にできる。実装は既存getrandom/sha2/subtle/base64を用いる。

## native terminalの根拠
third_party/alacritty_terminal/src/term/mod.rsはUnicodeWidthCharを元来使用するが、現在はcompatibility_width/extensionsでxterm再現を差し込んでいる（:290/:662/:1092等）。復元元のpublished0.26.0と現在のmemory patchを比較し、標準core＋16byte Cellへ整理できる。third_party/vteの通常byte parserを使い、旧xtermの応答文字列一致を完了条件にしない。OSCやVTの通常機能は保持する。

## nativeモデル / 分割
uuid1.29.2（cached published manifest、Rust1.89+）とserdeのtyped DTOを利用可能。数値時刻、現行schema version、UUID、厳格なvalidationで旧docを推測しない。protocol/extensionがUTF16に結合しているため、state/auth、protocol/extension、terminal/検証基盤を独立workへ分ける。cleanup後はアプリとして起動できるserver/CLI→PTY/Vueの結線を優先する。

## 性能 / 完了状態
Nodeは同条件の別新規stateで性能比較するだけ。fixtures/perf/conditions.jsonとperformance.mdの測定部品は通常の性能検証として保持する。初回資源調査/Cell予備比較は正式合格の代替にならない。現行Rustはlibraryと診断CLIが主で、server listen/TUI/desktop製品結線は未完了。
