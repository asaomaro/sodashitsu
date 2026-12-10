# Adopted browser sources

Source: `/workspaces/sodashitsu-main-live-assistant-agents`, commit `176b20258b2082fa92b70abebc07e08e3023caef`.
The `packages/web/src`, `packages/client-core/src`, `packages/protocol/src`, and `third_party/ask-form` trees are copied into their original relative layout. Test files are excluded initially; selected inherited tests will be copied with the features they exercise. The original server and build output are not copied.

Changes required to connect the current native protocol, and removal of old data migration and wire fallback paths, are recorded below. The original `packages/web/src/main.ts` and `actions/PrefsSync.ts` have been removed from the adopted tree; the fixed source remains available at the reference commit.

- `packages/web/src/components/NativeTabView.vue`: removed the old shared-tab migration button and operation.
- Excluded client-core `src/node/`, `src/nodeResourceIdentity.ts`, and `src/desktop/*.node.ts`: Node-only code outside the browser closure.
- `packages/web/src/store/session.ts`: do not derive a layout through the old-server fallback; the native projection must supply a layout.
- `packages/web/src/store/agentFork.ts`: put the current run spread before explicit fields to avoid duplicate-field type errors.
- `packages/web/src/native-main.ts`: working copy of the source composition root for native-only injection; it is the candidate composition entry point.
- `packages/protocol/src/model.ts`: source display types admit unknown host, version, terminal facts and git/agent observation. `ActionDispatcher.ts` treats unknown busy as requiring confirmation. The native projection does not claim the source wire protocol version or old size ownership.
- `packages/web/src/store/StoreAdapter.ts`: expose current-connection snapshot refresh and pane observation updates without repeating initial view restoration.
- `packages/web/src/components/SettingsDialog.vue`: show the unconnected authentication settings explicitly instead of mounting the source component that calls the legacy login-settings endpoint.
- `packages/web/src/term/ViewSync.ts` and `packages/protocol/src/messages.ts`: retain measured cell pixel dimensions for the native resize adapter. `store/session.ts` accepts a native size-permission check instead of inventing a source tab owner.
- `packages/web/src/term/ViewSync.ts`: refresh an otherwise unchanged view when selected pane or the first native paint changes.
- `ActionDispatcher.ts`, `ConfirmDialog.vue`, `ContextMenu.vue` and `store/view.ts`: the existing close confirmation displays and retains a native management witness; no target is closed without its matching prepared confirmation. Current-view limits and unsupported linked-worktree closure are reported rather than guessed.
- `store/StoreAdapter.ts`: when the selected pane disappears, use the new native focus as a repair hint; retain an already valid user selection.
- Browser-local view, preferences, theme and related keys use the native namespace; old preference seed/migration and old graph viewport fallback are removed.

- `native-main.ts` connects native terminal paint and view refresh; selection changes and each live subscription entry first paint refresh the measured view. Ordinary output does not refresh it.
