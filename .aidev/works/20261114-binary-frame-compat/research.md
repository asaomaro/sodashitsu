# 調査: binary codec の境界値

## 調査の問い

Q1: JSON/UTF-8/BOM と長さのどの挙動を維持するか。Q2: first work の実装アンカーはどこか。

## 判明した事実

- F1: binary は3種でID長は文字数ではなくUTF-8 byte数、255 byteまで。geometryはu16LE。
  根拠: 現行 `packages/protocol/src/frames.ts:19`, `:37`, `:66`（root/hashはfixtures/binary-frames.json）。
- F2: 現行 TextDecoder は先頭UTF-8 BOMを1つ取り除き、不正UTF-8を置換する。
  raw INPUT/OUTPUT bodyは復号しない。型検査はID header検査の後なので、未知型でもID欠落なら先にtruncatedエラー。
  根拠: 主エージェントが現行ソースを直接実行した `fixtures/binary-frames.json` の id-bom/snapshot-double-bom/unknown-truncated-id 等。
- F3: 観測はdecode288ケース/encode12ケース。固定seedの256 byte列ケースを含む。
  採取元はcommit176b20258b2082fa92b70abebc07e08e3023caef、frames.ts SHA256 f66ae0903cd7dcbe2fb8481f6a0468b118c9e965a9a4b56d4306af6961d5662f。
  根拠: `capture-oracle.mjs`, `fixtures/binary-frames.json`。
- F4: Rust APIはUTF-8のstrとu16 geometryに限定する。JS独自のNumber→u16 coercion/孤立UTF-16 surrogateをRust APIへ再現する必要はない。
  これはwireの差ではなく内部APIの定義域の選択。根拠: requirements AC1/AC2と全体designのwire-first方針。変更判断はdecisionsへ記録する。

## 影響範囲

crates/protocol、開発用inspect CLI、fixtures/tests/smokeのみ。server/PTY/UIには接続しない。

## 実現性 / リスク

BOM除去とlossyUTF-8を分け、Rust標準の置換がoracleと一致するかfixtureで判定する。
ツールチェーン1.100.0を絶対パスで確認した。fmt/clippyは採取時点で追加準備中で、成功はtest工程に記録する。

## 実装アンカー

- A1: 現行root `packages/protocol/src/frames.ts:19`, `:37`, `:66` — codecの唯一のoracle。
- A2: `fixtures/binary-frames.json` — 追加採取した入出力。capture-oracle.mjsでhashを照合して再生成。
- A3: Rust実装は未実装。予定 `crates/protocol/src/lib.rs`, `crates/sodactl/src/main.rs`。

## 実装時の注意

codecとdomain UUID検証を分離。空ID/不正文字列をcodecだけで新規拒否しない。
raw bodyはborrowし、文字列をlossy変換する必要がある場合だけ確保する。

## design への申し送り

CLI は診断専用。既存全CLIを置換しない。file/hex、stdout JSON、stderrエラーJSON、終了コード、入力上限を固定する。
GUI操作の追加はないのでUI規範の追加調査は対象なし。
