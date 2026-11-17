# 仕様: current PJの規約・スキル参照

## 概要
実sessionと明示workspace/PJへ結び付いたreadonly catalogueを作る。VueでClaude/Codexの参照候補、規約、選択したSKILL.md、同じskill内の相対text資料を表示する。候補は実CLIでの有効化・実行許可を意味しない。script/import/設定展開は一切実行しない。

## 設計方針
固定source、有限metadata、選択時本文読込。任意host root、汎用設定reader、Node wire互換、公開files.read経由の文書登録は追加しない。D3の代替比較を採用する。Coreの非Deserialize ticketをreadonly検証情報として内部利用し、write APIへ流さない。独立したreadonly IO ownerでfile保存枠やstate IOを占有しない。

## 対象範囲
- 新crate `crates/work-inspection` のtyped contract、metadata parser、source discovery、readonly catalogue/read。
- server `runtime/work`、狭い `runtime/files` binding bridge、HTTP work namespace、必須Shared/startup/shutdown接続。
- Vue strict client/controller、native dialog、Appへの操作導線とpublication/PTY隔離。
- 専用fixture、Core/runtime/API/browser検証、恒久smoke、利用文書。数十fileの見込みなのでtasksでCore/runtime/UIの単層分割を行う。
- operator/agent起動、machine/SSH、CLI/TUI、記憶/binding保存、会話転送、plugin cache全探索、任意source追加UIは後続。上位T7/T8全体の完了とはしない。

## 依拠する既存の事実
- `runtime/caller.rs::CallerGrant::check` は実session、`files/mod.rs::Broker::check` は同じruntimeのauth/statusを検査する。
- `panes/source.rs::workspace_version/with_current` と `files/scope.rs::binding/with_binding` がPJ epochとSource gateを持つ。IOはguard外で行う。
- `workspace-files/src/fs.rs::project/read/list` は実root identity、親chain、stable bytes/hash、UTF-8/通常file/単一linkを検査する。`ticket.rs::ProjectSpec/ReadTicket` は非Deserializeで本文/FDを持たない。
- `persist/src/file/directory.rs::ParentDir::open_with_policy/open_child/entry_metadata/names` はrootのcanonicalizeとliteral child/no-follow、有限列挙を提供する。
- `files/mod.rs::finish(Produced::Read)` は書込用Documentを登録する。この公開readをcatalogueへ使わない。
- `persist/src/operation.rs::OperationPool/Context` と `runtime/files/owner.rs::Owner/run` が実IO settlement/namespace lease/stopの実装例。新ownerも同じ所有原則を守る。
- `runtime/mod.rs::Shared` と `transport.rs` が必須managerと終了待ちの接点。
- `WorkspaceFiles.vue`、`file-client.ts`、`App.vue::managementOpen/syncFiles` はnative modal、one-read/current generation、PTY隔離の接点。
- 外部形式の根拠とparserの実probeは `research.md F1-F11`。現行にwork inspection serviceは無い（research A3/A4/A7、runtime/work・work.inspect等を検索）。

## Sourceと探索規則
入力はactual Sourceのworkspace PJと、起動時のtrusted environmentだけ。requestが絶対path/source rootを指定することはない。空/非絶対/4096byte超のconfigured homeは不採用として固定診断にする。環境を各requestで読み直さない。

1. PJをroot identityで固定する。祖先は最大16段で最寄り`.git` entryを探す（内容は読まず実行しない）。見つかればそのdirectoryまで、無ければPJだけを対象にする。探索上限ならpartial。探索途中のlink/実体変更は成功扱いにしない。
2. Codex projectは各対象directoryの`.agents/skills`、userはHOMEの`.agents/skills`とCODEX_HOME（未指定時HOME/.codex）の`skills`、adminは`/etc/codex/skills`。Claude projectは`.claude/skills`、userはCLAUDE_CONFIG_DIR（未指定時HOME/.claude）の`skills`。ルート自体の存在無しは正常な空。permission/不正type/child linkは診断付きpartial。
3. Codex規約候補はengine home `AGENTS.override.md`/`AGENTS.md`、各project directoryの同名。各directoryで非空override優先で一つ、projectは遠い祖先→PJ順。Claudeはuser `CLAUDE.md`、project各directoryの `CLAUDE.md`、`.claude/CLAUDE.md`、`CLAUDE.local.md` を固定順に併存表示。import/コマンド展開やCLI設定に応じた自動適用は再現しない。
4. skillはsource配下をliteral directoryだけ、深さ4/訪問2000まで探索し`SKILL.md`を見つけたdirectoryで降下を止める。`.git`/`.soda-tmp-*`は入らない。symbolic link、特殊file、hardlinkは参照しない。配置順はPJ→近い祖先→user→admin、source内は相対path辞書順。同名別実体は全て残す。二重登録された同じ物理SKILL identityは先に見つかった候補だけ残し、duplicate件数を示す。
5. PJ/HOME/明示engine home自体はtrusted configured rootとしてpinし、rootのsymlinkを許す。配下source/skill/resourceのsymlinkは拒否する。adminはfixed trusted root。祖先・configured rootの論理名と物理identityをcatalogueに保持し、再参照時に検査する。任意pathへのcanonicalize fallbackはしない。
6. 各返却itemはcanonical nonnil UUID、kind、source label、ancestor level（該当時）、source内relative path、versionを持つ。host絶対pathは返さない。完全性は `partial:boolean` と固定reason別count、duplicate countで示す。診断に任意ファイル名/OS例外/本文を載せない。

## Metadata
SKILL.mdは最大128KiB、先頭`---`と終端`---`で囲むheaderは最大16KiB。改行CRLF可。header無し/不正YAML/不正必須fieldは省略診断。Codexのname/descriptionは必須の非空String。Claudeではname省略時directory basename、description省略時本文最初の非空行を使い、default由来flagを返す。明示null/数値/bool/配列はdefaultへ救済しない。name最大64 Unicode scalar、description最大1024 scalar、NUL/制御文字（descriptionの改行/tabを除く）を拒否する。標準の小文字hyphen名前規則に合わない場合はwarning flagで表示し、CLIの利用可否を断定しない。unknown optional fieldは実行せず無視するがparser budgetの対象とする。

serde-saphyr=2.1.1、default features無し、deserializeのみ。Optionsはblocking closure内で作る。no_schema=true、with_snippet=false、unsupported tags/tagged field names/duplicate/merge拒否。1 document/depth8/flow depth8/events2048/nodes1024/decoded scalar32KiB/anchor0/alias0/merge0/include0。入力header byteも先に検査。library自由診断は固定invalid_metadataへ変換しログへ出さない。unknown field内の過大/深い値も同じ制限を受ける。

## インターフェース / データ構造
全endpointは実session認証のPOST `/api/v1/work/{inspect,read}`、JSONのみ。unknown namespace/path/method/content-type/duplicate・unknown keys/過大・深いJSONを固定errorへ。Node名のalias無し。

```text
InspectRequest {workspace_id: UUID, kind: "claude"|"codex"}
InspectReply {catalogue_id: UUID, workspace_id: UUID, kind, expires_at: safe UTC ms,
  partial: bool, diagnostics: [{code: fixed enum, count: positive u32}], duplicates: u32,
  skills: [{id: UUID, name, description, source, path, version: sha256,
            name_default: bool, description_default: bool, nonstandard_name: bool}],
  rules: [{id: UUID, source, path, version: sha256}]}
ReadRequest {catalogue_id: UUID, item_id: UUID, path: null|string}
ReadReply {catalogue_id, item_id, path: null|string, version: sha256, text: string}
```

`source`はobject `{role: "project"|"user"|"engine"|"admin", ancestor: null|u32}`。
projectはancestor=0（PJ）〜16、他roleはnullが必須で、固定表示名へ変換する。
source内relative pathと組み合わせて出所を表示し、絶対pathを含めない。

readのpath=nullは選択した規約/SKILL本体。path文字列はskill directoryからの相対資料だけ、規約itemでは拒否。pathは既存FilePathのliteral規則（4096byte/64components、absolute/空/./../backslash/NUL等拒否）を使い、SKILL.md自身はnullで指定する。source rootやitem pathの再指定は受けない。表示本文はplain textで最大512KiB（SKILL本体128KiB）。versionは実bytesのhash。version/UUID/enum/件数整合/optional shapeを双方で検査する。reply JSON上限3MiB+16KiB、request16KiB/depth6/nodes20000。

catalogueはcaller owner、workspace/PJ epoch、physical PJ ProjectSpec、kind、expiry、sources、item UUID→trusted ticket/relative path/metadata/hashの表を持つ。本文/FD/書込Documentは保持しない。user/global itemでも元のPJ identityを毎回再検査する。catalogueはopaque IDでありbearer権限ではない。

## 所有・状態遷移
FileBrokerに内部用 `InspectionBinding` snapshot/current-check APIを追加する。actual caller/session/PJ epoch検査を既存binding処理に委ね、private tableやmutable write ticketは公開しない。別runtime grantを拒否する。Source gate内はsmall binding/recordの検査・swapのみ、IO/await/parse/large drop無し。

readonly serviceはactive1、queue4、hard5秒/soft4秒、catalogue16全体/4session、TTL15分、retained logical bytes512KiB全体/128KiB catalogue（paths/source specs/metadata/ticketsも課金）。skill256/rule64/source64、directory2000/depth4、name enumeration128KiB。超過は検査済みpartial、認証/取消/identity/deadline失敗は結果採用しない。response/保持上限超過の残り候補はlimit診断とし、巨大構造の無制限一時保持をしない。source/path合計byteを追加前に検査する。

```mermaid
sequenceDiagram
  participant U as Vue
  participant W as work service
  participant S as actual Caller/Source
  participant I as owned blocking IO
  U->>W: inspect(workspace, kind)
  W->>S: current binding / admission
  W->>I: pin PJ, bounded discovery / metadata
  I->>I: verify roots/PJ, no code execution
  I-->>W: finite catalogue
  W->>S: auth + PJ epoch final check
  W-->>U: metadata + opaque ids
  U->>W: read(catalogue, item, relative resource?)
  W->>I: verify PJ/root/SKILL + stable text read + reverify
  W->>S: final current check
  W-->>U: actual bytes/hash
```

readはlisted rule/SKILLのmetadata/hashを前後で照合、resource時もSKILLの版を前後で照合し、PJ/source/parent chainを再検査する。変更ならchanged/stale、再探索や別root/itemへのfallback無し。ruleの優先対象（override出現等）が変わった場合もcatalogueをchangedにする。catalogue取得後に新skillが増えることはsnapshotから見えず明示更新で発見する。

accepted IOはHTTP observer abort/timeoutでもownerが実settlementまで保持する。pending/activeはrevocation・Source変更・stopで取消し、cancel後もpermit/StateFiles namespace leaseを実IO終結まで保持。observer閉鎖後はcatalogueを採用しない。ownerはwatch/通知/実settlementで動きidle polling無し。故障はClients fault、shutdownはqueueを閉じactual IOをjoinしてからStateFilesを解放する。expiry/owner失効のrecordはpruneしてguard外でdropする。

## Vueの振る舞い
workspace操作「規約・スキル」からnative `<dialog>`、heading/種別select/明示更新/検索input/通常button一覧/readonly本文/相対資料input/戻る/閉じるを出す。headingとPJ名・種別・出所・snapshot期限・partial理由を表示する。PJ無しは設定への案内と閉じるのみ、別PJへfallbackしない。規約も候補と表示する。本文はtextContent/readonly textarea、Markdown HTMLやcommandを評価しない。

open/kind変更/更新は明示inspect intent。skill/rule/resource選択は明示read intent。one actual owned HTTP read、latest generation、connection epoch/PJ-only generation、現在catalogue/itemを照合し、全てのSource publicationでcurrentnessを同期する。無関係workspace変更は選択を維持。PJ変更/往復/切断/失効/expiryは表示をstaleにし新PJへ自動再送しない。待機中の新intentは古い結果を破棄し、必要ならsettlement後に最新一件だけ処理する。closeはdisposeして以後の結果を採用しない。read失敗で既存本文を現行と装わず、選択/版を明示して再選択/更新を案内する。

openでheadingへfocus、Tab循環とEscapeはdialogのnative機構（IME composing中の独自キー処理なし）。結果/更新/種別/PJ変更の遅い完了でfocusを動かさない。busy操作はaria-disabledと実handler guardで二重送信を防ぎ、現在focused buttonをDOMから無条件に外さない。close時の起点が現在接続/PJに属し可視なら戻し、消失時は現在のworkspace操作へ戻す。modal中はApp managementOpenでPTY入力/貼付/ホイール/既存shortcutを遮断し、closeで再送しない。

## エラー処理 / 異常系
HTTP codes: authentication_required(401)、work_not_found(404、他owner/expired/unknown)、work_invalid(400)、work_stale/work_changed/work_unsupported(409)、work_busy(429)、work_timeout(504)、work_cancelled/work_io/work_internal(503)。未知method405/Allow:POST。error bodyは `{error:{code}}` のみ。OS例外/絶対path/本文/tokenをresponse/logへ出さない。不存在sourceは空、invalid metadata等は固定partial count。operationのhard deadline/取消/停止/実体変更をpartial成功に変えない。

## ドメイン固有の考慮
実体UUID/current auth/通常native restartを維持し、旧保存形式や移行コードを足さない。JS拡張Node/Python音声/必要WebView方針不変更。実行可能性や認証をスキルmetadataから作らない。検証は専用HOME/config/PJ/admin fixture（Coreのtrusted source入力でadminを差し替え、製品HTTPから任意rootは指定不可）だけ。元repo/固定参照/実HOME/稼働PTYを不変更。正式他OS/性能は後続。

## 受け入れ基準との対応
- AC1: 実CallerGrant/Sourceからのみbindingを作り、専用PJ/APIで別owner・epoch往復・実体置換を入力し、global読取でもPJ再検査を確認する。
- AC2: private HOME/PJ/config/admin fixtureに実file・同名・不正YAML・link・特殊file・不正bytes・過大textを配置し、固定source/partialと安全拒否を確認する。
- AC3: kindを実requestから指定し、fixture規約/metadata/SKILL/resourceを読む。metadata/SKILL/sourceの差替えを挟みchangedを確認し、実行sentinelが作られないことを確認する。
- AC4: fixture件数/byte/depthとblocked IO gate/取消/stopを入力し、有限admission/実settlement/lease保持、実PTYへの非干渉を確認する。
- AC5: 実HTTPのunknown/duplicate/深いJSON・owner失効・期限を入力し、strict contract/fixed error/秘密非露出/cleanupを確認する。
- AC6: 実serverにprivate fixtureを接続しserved VueでPJ/kind/list/rules/body/resource/back/partial/error/lateを操作する。実build完了後のみbrowserを起動する。
- AC7: 重要guardを実変異→build→named FAILED→exact復元で検証、関連回帰・committed独立target恒久smoke・taskcheck/cross/fresh finalを行い、上位残機能を記録する。
- AC-I1: served dialogをworkspace起点/close/Escapeで操作し、PJ未設定fixtureで設定案内を確認する。
- AC-I2: 種別/更新/選択/resource/戻るを明示操作し、変更gate/失敗/late HTTPを入力して混在と自動再送が無いことを観測する。
- AC-I3: 実browserのTab/Enter/本文選択/検索/IMEで一巡し、通常controlの操作を確認する。
- AC-I4: 実browserで起点消失/現在focus/PJ切替/遅延完了を入力し、開閉時focusと非奪取を観測する。
- AC-I5: 実PTY付きserved dialogでキー/ホイール/貼付/開閉/更新を行い、PTY bytesとHTTP送信数を観測する。
