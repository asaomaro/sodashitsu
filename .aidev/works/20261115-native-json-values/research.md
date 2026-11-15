# 調査: native有界JSON

## root一次確認 / アンカー
- A1: protocol/Cargo.tomlはjson featureにserde/serde_json、json-valuesにryu-js。src/raw_json.rsはRawValue/Utf16String、src/json_values/mod.rsはECMA出力/特殊な数値/UTF16 quote/work-scratch予算。新coreはこれらへ委譲せず標準Valueを使用できる。
- A2: extension-host request.rs/reply.rs、controller/ports.rs/pump.rsを直読。旧RequestはUTF16＋borrowed RawJson、reply/handler resultはNormalizedJsonで結合し、config/approval/stateもRawJsonを使う。新coreを先に独立させてからconsumerを直接更新する分割が必要。旧moduleの完全除去はこのleafで完了しない。
- A3: cached serde_json1.0.154 src/value/de.rs:22–145を直読。標準Value visitorはi64/u64/f64/string/array/mapを生成し、mapはinsertで重複を上書きする。通常のtree構築前に制約を差し込むにはDeserializeSeed/Visitorが適切。serde_core1.0.229 src/de/mod.rsのDeserializeSeed/Visitor/SeqAccess/MapAccessを参照できる。
- A4: 既存domainのnative f64 roundtripはserde_json float_roundtripで検証済み。このfeatureは標準f64の保存精度のためでJS正規化ではない。protocolも同じfeatureを使える。現workspaceにはarbitrary_precision/preserve_orderを有効化した宣言なし（manifest探索）。新parserのMapは通常のString keyを明示的に保持し、重複は拒否する。
- A5: native domain lib.rsのBoundedWriterは出力byte制限をstreamingで実装している。新coreでも有界writerを使い、Value解析はnode/depthを各seedで消費してから構築すれば巨大treeを作り終えてからの検査を避けられる。serde標準syntax/UTF8検証はそのまま使う。
- A6: 現smokeはauth/domain/frames/lines/streamsの5入口。native JSONのproduction exampleをjson featureだけで追加でき、追加packageは不要。旧原典fixtureを再採取/照合する必要はない。

## 設計へ
Input4MiB/output8MiB、Value node65536/depth64以下を硬い上限にし、default depth48。keyは独立Value nodeではないがobject entryは子Value nodeを消費する。String/keyの割当はinput byte上限でも有界。object重複は解釈後のString keyで拒否。

各DeserializeSeedがdepth/nodeを先に消費し、serde Visitorが標準Valueを組む。encoderは既存Valueを同じdepth/nodeで検証してから標準serializerへ渡し、writerは容量検査後に追加する。errorは固定値で入力を含めない。旧JS正規化やUTF16 aliasを提供しない。

## 残る領域
request/reply/controller切替、config/approval/state/launchと旧module削除は続くleaf。現在のcore受入を親T2全体や実service/性能完了とは扱わない。
