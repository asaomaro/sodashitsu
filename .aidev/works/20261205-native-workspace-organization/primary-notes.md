# rootの一次照合

- TS固定参照 `/workspaces/sodashitsu-main-live-assistant-agents` HEAD `176b20258b2082fa92b70abebc07e08e3023caef`。Rust開始main `227d8c7a353fcc27d1d5de542aba84353c1a6f4f`。
- TS ActionDispatcher.ts:1655–1713を直読。改名フォームに現labelを入れ、明示確定でworkspace.rename、空欄時はTS自動名へ戻す。nativeの空label/既定表示は既存契約を使い、自動名追随や旧aliasを模倣しない。
- TS同1557–1573、surface/methods/{workspace,group,item}.tsを直読。workspace前/後の同じ入れ物内の移動、manual group CRUD/所属/反転、item.move/move_by。グループ削除はworkspace削除と別。
- TS SessionModel.ts:519–632を直読。createGroup(label,target?)はUUID/未折畳み、新groupを「グループなし」の直前へ作りtarget項目があれば入れる。renameはlabelのみ。toggleは最新boolをactor側で反転。deleteはmemberを未所属末尾へ順に出しworkspace/runを残す。addは宛先末尾、removeは未所属末尾。同一所属内のmove、端は巡回せずfalse。TSのrepo/worktree代表項目は一括所属という機能を持つが、旧layoutやfallbackはnativeへ持ち込まない。nativeで必要な対象のまとまりは既存Git/worktree/graph契約と照合してdesignへ。
- TS SessionService.ts:785–842を直読。移動はmoved:true時だけsidebar変更を配信、group作成/所属/削除は共通publishSidebarChanges、改名/折畳みはgroup.updatedとpersist.touch。nativeは既存状態配信/保存ownerを使い、イベント文字列の互換を作らない。
- 固定TS Web/client-coreからwork.binding呼出しは未検出、docs/remote-work.md:91–104はCLI bind/status/unbind。WorkAgentRequests.vue:27はwork.agent_launchの承認起動であり任意binding管理ではない。架空の管理GUIを足さない。
- native model.rs Snapshot.groups、Workspace.group_id、Group{id,label,collapsed}とvalidate.rsを直読。UUID/上限/参照を既に検査する。operations.rs Edit全列挙にRenameWorkspaceはあるがgroups/MoveWorkspaceはない。RenameWorkspaceはlabelのみを変更し、通常のplan検証へ進む。文字列は既存currentの16KiB/NUL拒否/空欄許可を保持し、sourceと一字一句同じにする必要はない。
- native Web WorkspaceSession.vue Modal/WorkspaceEditにworkspace改名なし、sidebarはworkspacesをflat表示。CLI workspace.rs147/459と通常TUI workspace管理は既存RenameWorkspaceを持つ。docs/tui.mdと前work20261129-native-tui-workspace-managementを再利用する。
- 全実行・一次外部照合・state/承認/checkmarks/Gitはroot。委譲するSolはcurrent内部探索/文書、Terraはsource/test準備/独立点検。未読TSが必要になったらrootへ具体的アンカーを返すこと。

## 追加のroot一次読解

- TS Sidebar.vue:190–221/268–294はmanual groupが畳まれても現在workspace行だけを残す。repo/worktree itemはheadとchildを描き、unit折畳み時は現在行だけ表示、dragIdsは項目内全workspace。ContextMenu.vue:401–434/584–600はworkspace対象UUIDから所属変更/解除、新規groupは現在workspace対象、group見出しから改名等。TuiDispatcher.ts:570–706も同じ通常単一RPC経路を使い、旧server用の二段fallbackはnative対象外。TS Sidebar:586–609のD&Dは同containerだけ/別container拒否、名前順はtop並替え拒否というTS固有表示設定がある。nativeへD&Dや旧sort互換を必須化しない。
- TS client-core/workspace/sidebarLayout.ts:84–167をroot直読。insertGroupは未所属の直前、moveItemは自分/別container拒否・同位置ならaccepted、moveItemByは隣と交換・端はfalse、addは旧位置から除去→新group末尾、removeは未所属末尾、deleteはmember順を保って未所属末尾。単純な操作ロジックの索引として使い、旧r:/w:/g:/u参照形式をRust保存へ導入しない。workspaceGrouping.ts:90–126はrepo代表をr項目、本体先頭＋残り現順にし、畳んでも現在workspaceを表示する。
- TS SessionService.ts:409–425共通出口はupdated workspace→sidebar layout→flat orderの順に配信し最後にpersist.touch。旧画面向けイベントの併配信はnative不要。終端を複製せず既存native state owner/通常保存へまとめる。
- rootがcurrent bridge/dispatch.rs:68–87/229–238を直読。workspace-operationsはpath単位の遠隔許可リストに入り同routerへ渡る。新domain Editを公開JSONでdeserialize可能にすると専用入口を別に作っても一般routeから露出し得る。local-onlyの新操作はnormal grant境界と、domain側のskip_deserializing等により既存汎用routeから入らない構造を検討する。既存の許可済みworkspace操作は壊さない。
- W3C [APG Modal Dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)を2026-12-05にroot直読。内側への初期focus、Tab/Shift+Tab循環、Escape、可視の閉じる操作、閉鎖後は呼出元か後続作業に沿う場所へ復帰。長い内容は見出しfocus、影響確認は安全なボタンが適切。既存native dialogと比較し、DOM除去/利用者focusの境界も前workの実fixを再利用する。
- W3C [APG Disclosure](https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/)を同日root直読。buttonと表示対象の組、Enter/Spaceで操作、表示に応じたaria-expanded、対象aria-controlsは任意。native buttonで実装すれば余分なキーハンドラで二重反転させない。

- rootがauth/secret.rsとhttp.rs126–133、lifecycle.rs348を直読。Secretはbridge属性を持ち、http sessionはbridge realmではactor.secret、通常はcookieから読む。normal grant判定も!secret.is_bridgeを使う。CLIの通常HTTPを使う専用metadata操作は、handlerとownerの明示bridge拒否と同Hub正常session再照合を検討でき、CLIのために架空WS grantを用意しない。http/work.rs115がcaller.session().is_bridge()拒否の既存例。
