# native拡張登録model

`registration` featureは、Node製JS拡張とnative Rust拡張の登録内容を表す恒久的coreです。旧config/approval/launchへの変換・alias・委譲は含みません。`store`/`controller`はこのnative型を直接利用し、default resolverがexecutionからNative/JavaScriptを選びます。Linuxの隔離試験で実際のRust製・Node製拡張を起動確認しています。

```json
{
  "schema_version": 1,
  "extensions": [
    {
      "id": "demo",
      "execution": {"kind": "native", "program": "/absolute/demo", "args": []},
      "allow": ["agent-start"],
      "main_view": {"title": "主画面", "display": "main"},
      "views": [{"id": "info", "title": "情報", "placements": ["right"], "terminal": "markdown"}]
    }
  ]
}
```

Documentはschema_version整数1/extensions必須、最大16件です。Entryはid/execution必須。idは小文字か数字で始まるASCII小文字・数字・`_`・`-`の1〜64文字、一意です。旧command/tabView/onUnresponsive等の別名、unknown field、重複JSON key、孤立surrogate、非有限数、BOMを拒否します。

executionは`kind:native`のprogram/args、または`kind:javascript`のscript/args/nodeです。Nodeのnodeは省略可能。program/script/node/cwdは実行先OSの標準Pathで絶対パス、最大4096bytes、制御文字なし。実在・所有・権限はここで確認せず、後続のIO/起動が担います。argsは最大64件、各8192bytes・合計32768bytes、NULを拒否します。空白・改行・`$(...)`等は文字列として保持し、shellへ展開しません。

通常defaultはdescription:null、enabled:true、allow:[]、main_view:null、views:[]、on_unresponsive:pass、cwd:null、args:[]。cwdはuser scopeだけで指定でき、projectで指定すると拒否します。allowはscript-html/agent-start/desktop-agentで重複不可、canonical出力では名称順。on_unresponsiveはpass/block。説明は最大200 Unicode文字/800bytes、制御文字を拒否し、空文字は保持します。

nullを受理するのはOption項目のdescription/main_view/cwd、javascript.node、主画面のmobile_display/terminal_display、追加viewのterminalだけです。欠落/nullはNoneとなり、canonical出力はnullです。それ以外のdefault項目は欠落だけでdefaultを適用し、明示nullを拒否します。

main_viewは主画面用のtitle/display必須、mobile_display/terminal_display optional、requires_project:false。display識別子はASCII大小英数字・`_`・`-`の1〜32文字です。追加viewsは最大16件でid/title/placements必須。titleは1〜80 Unicode文字/320bytesで制御文字なし。view idはentryと同文法で一意です。

placementsはright/left/top/bottom/float/band-top/band-bottomの非空・重複なし。targetsはtab/pane、非空・重複なしでdefault両方。assistant/requires_projectはdefaultfalse。terminalはtext/markdown/htmlのoptional文字列enumです。旧`terminal:{format:...}`は読みません。view配列と配置・対象の宣言順は保持します。

入力・canonical出力は64KiB、depth8/node4096です。標準JSONはValue生成前に制限し、typed shapeと全fieldの検証後、defaultによるcanonical出力の膨張も検査します。Entry/Documentはprivate値を保持し、変更できる参照やDeserializeを公開しません。Entry::from_valueも全検証を通り、getterで取った値を変更して内部へ戻す経路はありません。Debugと固定enumエラーに本文・path・argvを出しません。Scopeは読み取り時の文脈として保持し、JSONのfieldにはしません。

```sh
./scripts/smoke --registration
```

この入口はproduction registration featureだけのメモリ内検証です。実ファイルの読込と承認は`./scripts/smoke --config`、実子の起動・要求/応答・停止は`./scripts/smoke --controller`、実行環境とargvは`./scripts/smoke --launch`で確認します。

設定成功は承認や実行許可ではありません。旧config/approval/raw_jsonのexport/feature/未使用sourceとimplicit command起動、拡張専用oracle/generatorは削除済みです。端末互換profile/旧toolsの整理は親T3へ続きます。実server/Vue/package/services・他OS/正式性能は後続です。
