# レビューガイド: current app domain / Hub / Source / baseline Vue

現在documentだけを読む。Workspace.project_dirはrequired nullable、Pane.contentはTerminal/App排他、Tab.viewsはUUID instance列。保存にrun/title/Entryのshadow copyは作らない。AppEditはDeserialize無しで、ordinary topology HTTPから将来のapp admissionを迂回させない。

保存はwriter→pool受理→有限monitor owner→actual rename/cleanup settlement→DomainSave。Replacedの報告はHubへ渡し、Source公開後にfaultする。receiver不在はmonitor、Hub喪失はState Guardがfaultを所有する。HubのPublicationはactual保存とSource公開を分け、公開後cleanup errorでslot/構造を古い状態へ戻さない。

slots/run生成/launch/PTY APIはterminalだけ。全64paneはdomainを数える。app closeでslot不在は正常、実terminal slotの欠落は不完全回収として拒否する。pane target viewは削除、tab targetは同UUIDのまま生存実paneへreanchorする。

SourceはDoc/revisionを同lockに置き、Registry先行→Doc+revision→guard外watchの順。with_versionはactual Arc/expected版/publication fenceを照合し、版枯渇を保存前拒否。explicit projectとreal anchorだけのview metadataを拡張/既存display guardへ反映する。

Vueは同じcurrent strict形だけを読み、Clientへterminal set、DisplayClientへ実visible pane setを渡す。old terminal statusが残ってもappにTerminalPaneをmountしない。appの完成表示/実grant付きadmissionとsemantic操作は03/04/05が担当し、本子のtrusted internal/SFC fixtureをその受入と呼ばない。
