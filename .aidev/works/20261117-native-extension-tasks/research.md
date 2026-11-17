# 調査: 拡張から新しい作業ペインへのタスク依頼

調査時点: 2026-11-17 / native HEAD 3984f5d。rootが一次sourceを直読した変更前の索引。外部CLIへの実prompt、実資格情報の読出しは行わない。

## 調査の問い
- Q1: 種類と初期指示の形式、導入可否は何で確認できるか。
- Q2: 現在の権限・instance/project世代をどこで確認するか。
- Q3: 保存、新pane、起動、取消、結果確認の境界はどこか。
- Q4: 確認した指示とcwdを置換から保護できるか。
- Q5: 実画面の操作規範と既存SDKへの接点は何か。

## 判明した事実
- F1 (Q1): 固定参照 `packages/server/src/extensions/TaskAgentLauncher.ts` の TASK_AGENT_KINDS は claude/codex/muse/agy/copilot の5種類。固定参照 docs/extensions.md の2種類の説明はこの実装一覧を反映していない。旧camelCase・operator切替・shell文字列はcurrent契約の前提にしない。
- F2 (Q1): claude/codex/museのインストール済みCLIをprivate HOME/configでhelpのみ実行し、各usageに位置引数PROMPTがあることを確認した。agy helpは --prompt-interactive / -i を初期指示後に継続する形式と記載する。exitは全て0。記録は cli-help-probes.json（rawのprivate保存先/SHA/抽出usage）。Museはlauncher wrapperに自己更新処理があるため、wrapperのactive_binary実装を読み、実ELFを直接help実行した。copilotはWindows npm shimまでの導入metadataのみで、実行可能なLinux agentとしての動作は未検証。
- F3 (Q1): 公式資料もinteractive初期指示を区別する。claudeは位置引数、Codex TUIのcli.rsもoptional positional PROMPT、AGYは --prompt-interactive、Copilotは -i PROMPT。headlessのprint/execで置き換える根拠はない。[Claude](https://code.claude.com/docs/en/cli-reference)、[Codex一次source](https://raw.githubusercontent.com/openai/codex/main/codex-rs/tui/src/cli.rs)、[AGY](https://antigravity.google/docs/cli/reference)、[Copilot](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference)。[Muse概要](https://dev.meta.ai/docs/muse-code)はbare interactiveとexecを区別し、位置引数の直接根拠はF2のactual help。OpenAIは先にlocal公式wrapper `@openai/codex/bin/codex.js` のargv転送を確認した。
- F4 (Q1): 固定参照 agent/agentKinds.ts のavailableはPATH中の実行体有無であり、ログイン・依存・モデル実行の成功保証ではない。今回も実アカウントでの準備状態は調べていない。
- F5 (Q2): native `crates/extension-host/src/controller/model.rs:974` Authority::with_pane_binding は実run、現在scope/allow、期待workspaceを単一Registry guardで確認する。guard内でawait・再入・通知は禁止。`server/src/runtime/apps/targets.rs:218` artifact_binding はmain/view宣言・key・instance・明示projectを現在documentで解決する値であり、権限そのものではない。
- F6 (Q2): `server/src/runtime/panes/source.rs:76` artifact_version は同じreadのdocumentとinstance所有世代を返す。`source/artifacts.rs` は所有metadataの変更だけを世代へ反映し、無関係なfocus/label/saved_msで古い仕事を失効させない。publishのlock順はRegistry→Source。private名称を一般化して共有可能だが、別の世代mapを追加する必要はない。
- F7 (Q3): `server/src/runtime/panes/topology.rs:54` apply_change_inner は追加terminalを実launchしてから保存／publishする。通常追加のこの順番をtaskにそのまま利用すると、保存が失敗した時点でagentが既に仕事を始め得る。`panes/hub.rs:178` publishはTargetEffectと公開成否を区別する。
- F8 (Q3): `panes/mod.rs:47` Jobは実auth Secret必須、AppJobも実GUI grant前提。拡張AuthorityはGUI sessionではない。task専用のtyped Hub jobを設ける接点があり、偽Secret/ConnectionGrantは不要。
- F9 (Q3): `panes/hub.rs:37,142` Slot::new/State::newは保存済みterminalを未起動slotへ復元する。起動には明示Startが必要。`hub.rs:229` launchは保存shellをprogramとしてargs無しで起動する。`domain/operations.rs:318` SplitPaneはfocusを新paneへ変更するため、background taskの作成にそのまま流用すると利用者の現在入力を切り替える。
- F10 (Q3): `panes/owner.rs:127` startは実spawnをspawn_blockingへ所有移譲し、spawn_ownedは公開前に独立ExitObserver/StateFiles leaseを保持する。caller Dropをprocess終了の証拠として扱わない。`pty/src/model.rs:31` SpawnSpecはdirect program/argv/cwdを提供するが、Debugはargv/envも表示するので指示を含むspecの診断出力は不可。
- F11 (Q4): `crates/artifacts/src/file.rs` SelectedFile::open/stat/read はproject rootとselected FDを保持し、相対pathの全要素NOFOLLOW、regular file、stamp/ctime/nlink、rootと中間dirのidentity、読出し前後を確認する。openにはexpected Stampが必要。readは64KiB単位。rootの生FDを公開するAPIはない。通常ファイルの安全な読出しはHTTP tokenやscript許可から独立している。
- F12 (Q4): 実native Pty::spawnを使う隔離probeで、projectをrenameして元pathを別dirへのsymlinkに替えた後でも、CLOEXECのpinned directory FDを所有したblocking closureから `/proc/self/fd/N` をcwdに指定して元inodeで起動できた。exec後のFD非残留、exit0/reap/IOdrainも確認。再現source・manifest・結果は research-probes/。これはLinuxでの実現性だけで、productの権限・取消・保存との統合を証明しない。
- F13 (Q5): `web/src/display-frame/sanitize.ts` はlabel/select/input/button/formとARIAを許すがautofocus/任意scriptは許さない。`static.ts` のtrustedFormDataはfile無し・文字列8KiB上限。現在display id/versionとFocusLeaseを既存FrameHostへ結ぶ。新しいcustom keyboard widgetは不要。
- F14 (Q5): [W3C Button Pattern](https://www.w3.org/WAI/ARIA/apg/patterns/button/)はSpace/Enterで実行し、actionの文脈に応じfocusを扱う。[W3C form labels](https://www.w3.org/WAI/tutorials/forms/labels/)はselectを含む入力にlabelを結ぶ。既存native HTML formのTab/Enterとこの規範は整合する。独自dialogでなく同じ面の確認段階を用いれば、取消は入力へ戻り、遅い結果でfocus移動を作らずに済む。
- F15 (Q5): Featuresのevents上限8は既存base/display/appで使用済み（extension-host/controller/ports.rs と protocol feature validation）。task resultに新eventを無条件追加する根拠はない。既知IDの状態読出しは新規起動と別のmethodにできる。

## 影響範囲 / 実装アンカー
- A1: `crates/artifacts/src/file.rs` SelectedFile — 安全なfile選択と検証。snapshot用に非権限metadataのproject identityを参照する小APIが必要になり得る。
- A2: `crates/domain/src/operations.rs` SessionDocument::plan / split_leaf — 新UUIDで同tab background paneを作るpure plan。public Deserialize Editへprivileged起動引数を足さない。
- A3: `crates/server/src/runtime/panes/{mod.rs,hub.rs,topology.rs,owner.rs}` — typed task job、保存した未起動slot、現在性を再検査した起動commit、owned process/lease。
- A4: `crates/server/src/runtime/{apps/targets.rs,panes/source.rs,panes/source/artifacts.rs}` — 同じinstance/project所有世代をartifactとtaskで共有するprivate rename。
- A5: `crates/server/src/runtime/artifacts/{owner.rs,targets.rs}` / extension provider — 所有task・guard順の参照。artifact公開tokenをtask file読出しに流用しない。
- A6: `crates/extension-sdk/src`, `packages/extension-sdk/src`, 同examples、`web/tests`、`scripts/smoke` — strict current SDK、static form、実author/browser、恒久外部smoke。

## 実現性 / リスク / 実装時の注意
- Linux direct argv / pinned cwdの実現性は確認済み。他OS、実provider依存/ログイン、正式資源改善は未検証。
- instruction snapshotをargvで渡す場合、OS上の同一利用者にはprocess argvを観察され得る。HTTP/SDK診断へは出さず、process拡張をOS sandboxとして説明しない。任意shell文字列を作らない。
- actual spawnのclosureがcwd FDを所有しなければ、caller取消時のFD再利用で誤cwdを起こし得る。future側だけの保持では不足。
- kind可否の試験は試験専用PATH/HOMEと実行体のみ。real PATHへのfallbackや有料promptは行わない。
- 固定参照/元repo/稼働server/state/credentialsは不変更。調査probeのtargetはtmp内だけ。

## designへの申し送り
- file pathをCLIに再読出しさせる代わりに、確認済みUTF8 snapshotを一度だけdirect argvに渡す案を採る。64KiB/NUL/UTF8を明確化し、snapshotとpinned cwdを同じroot identityで結ぶ。
- 通常topology追加と別に、未起動paneを保存/publication後、現在Authority/instance世代を再検査して起動commitする。保存結果不明、生成済みpane、起動commit以後のcaller取消を別の状態として扱う。
- logical operation UUIDとtransport request IDを分離し、既知結果の読出しと未知の再送を区別する。新task eventや無制限pollは導入しない。
- 追加ペインの通常restartが元taskを再実行しないよう、一回分の指示/argvを通常保存へ含めない。focusも維持する。
- Hub/保存/実processとSDK/UIの境界を跨ぐためarchitecture工程を挟む。数十fileの見込みはtasksで単層split判定する。operator/desktopは上位T7の未完了を維持する。
