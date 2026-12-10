import type { ExtensionInfo, ExtensionListResult } from '@sodashitsu/protocol';
import type { Catalog } from '../../../../../src/extensions';

// An unavailable display count or approval lookup is not zero or an approval.
export type NativeExtensionInfo = Omit<ExtensionInfo, 'approval' | 'displays'> & {
  digest: string;
  managed: boolean;
  savedDecision: 'approved' | 'denied' | null;
  approvalStatus: 'approved' | 'denied' | 'none' | null;
  groupWritable: boolean;
  displays: number | null;
};
export type NativeExtensionList = Omit<ExtensionListResult, 'extensions' | 'approvals'> & {
  extensions: NativeExtensionInfo[];
  problemsOmitted: number;
};

export function projectCatalog(catalog: Catalog): NativeExtensionList {
  return {
    userConfigPath: catalog.sources[0]!.config_path,
    problemsOmitted: catalog.problems_omitted,
    problems: catalog.problems.map(p => ({ scope: p.scope ?? 'state', path: p.path, problem: p.message })),
    extensions: catalog.extensions.map(e => {
      const source = catalog.sources[e.source]!;
      const state = e.decision === 'pending' || e.decision === 'denied' || e.decision === 'disabled'
        ? e.decision : e.state;
      const exit = e.last_exit;
      return {
        key: e.key,
        id: e.id,
        scope: e.scope,
        ...(source.root === null ? {} : { root: source.root }),
        configPath: source.config_path,
        ...(e.description === null ? {} : { description: e.description }),
        allow: e.allow,
        onUnresponsive: e.on_unresponsive,
        state,
        enabledInConfig: e.configured_enabled,
        disabledByUser: e.disabled_by_user,
        failures: e.failures,
        ...(e.run_id === null ? {} : { runId: e.run_id }),
        digest: e.digest,
        managed: e.managed,
        savedDecision: e.saved_decision,
        approvalStatus: e.approval,
        groupWritable: e.group_writable,
        displays: e.display_count,
        ...(exit ? { lastExit: { code: exit.code, signal: exit.signal === null ? null : String(exit.signal),
          at: String(exit.at), reason: exit.reason } } : {}),
      };
    }),
  };
}
