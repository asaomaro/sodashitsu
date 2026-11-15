# 調査: native承認core

## root一次確認 / 実装アンカー
- A1: 旧src/approval.rs entry_digest/ApprovalEntry/Record/Lookup/plan_changeをroot直読。hashは旧UTF16 stringify・固定field subset（views除外）、snapshotもcommand中心。lookupはapprovedを先に照合、Denyは旧approvedを保持する。これをbyte再現する必要はない。
- A2: 旧Recordの時刻はUtf16String、retentionはISO判定やLegacyOrderingRequiredを持つ。新coreの記録用時刻はu64 epoch msにでき、latest explicit decisionにすれば時刻やICU比較で権限を決める必要がない。records256/file512KiBは通常の資源上限として再利用するが、間引きはせず上限拒否へ明確化。
- A3: native registration::Entryはprivate wire/readonly、to_json/to_valueは全field/default/permission順を含む標準canonical値。Scopeはcontextで保持。new core/featureはd27543dまで検証済み。root/sourceと全fieldの変化をSHA256へ含め、nativeEntryだけを受ける境界を作れる。
- A4: 旧store/approval.rs Snapshot/Mutation::validate/planは旧parse/日時/型に結合。controller/actions.rsはutc_msから旧ISO/UTF16へ変換、reconcileは旧config/approvalを読む。native registration→native trust→全consumer直接切替/旧module削除の順なら一時adapterなしで小さく検証できる。旧Store/Controllerはこのleafでは変更しない。
- A5: host Cargoはsha2 0.11.1をoptional configで使用済み。new trust featureをregistration+sha2へ結び、同じ標準hash実装を使える。protocol native JSONは生成前input/depth/nodeと有界outputを提供。libにtrust公開、tests/trustとproduction trust_smokeは新規。
- A6: native state key文法はuser:id/project:64lowerhex:id、native id上限64・root pathは絶対UTF8。現在のsmokeはnative9入口。trustのinstance_keyは通常のrootUTF8 SHA256でこの文法へ収まる。実root canonical化・file信頼・screen許可/受理済所有はconsumer結線後の責務。

## 実装時の注意 / designへ
新coreへ旧型のreader/formatter/aliasを導入しない。private不変条件を保ち、公開validated型にDeserializeを作らない。承認snapshotはnativeEntryのProject scope/id/root/digest整合を検査する。previous snapshotは比較表示だけでlookup権限へ使わない。未知schemaや不正payloadは固定error。旧modelがまだ現行consumerに残ることと親T2未完了を明示する。
