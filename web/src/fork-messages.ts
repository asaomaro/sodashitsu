import type { ForkFailureReason, ForkGitReason, ForkProgress, ForkUnavailableReason } from './agent-fork';

export const forkUnavailable: Record<ForkUnavailableReason, string> = {
  no_session_id: '進行中の会話が報告されていません。',
  bad_session_id: '現在の会話IDが無効です。',
  wrong_engine: 'このエージェントは会話の分岐に対応していません。',
  no_agent: '端末の前面にClaude Codeが見つかりません。',
  reported_agent_changed: '会話を報告したエージェントが入れ替わりました。',
  unsupported_shell: 'このシェルは会話の分岐に対応していません。',
  working_directory_unavailable: '現在の作業ディレクトリを確認できません。',
  executable_unavailable: '分岐先で使うClaude Codeが見つかりません。',
};

export const forkWorktreeUnavailable: Record<ForkUnavailableReason | ForkGitReason, string> = {
  ...forkUnavailable,
  not_git_repository: '現在の作業場所はGitリポジトリの中にありません。',
  no_head: '分岐元にコミットがありません。',
  invalid_branch: 'Gitで使えるブランチ名を入力してください。',
  branch_name_conflict: '入力した名前は既存のブランチ名と階層が衝突しています。',
  git_unavailable: 'サーバーでGitを使えません。',
  git_read_failed: 'Gitの状態を確認できませんでした。',
  changed: '確認したGitの状態が変わりました。候補を確認し直してください。',
  branch_exists: 'そのブランチ名は既に使われています。',
  target_occupied: '予定したworktreeの場所は既に使われています。',
  repository_busy: 'このリポジトリで別のworktreeを準備しています。',
};

const failures: Record<ForkFailureReason, string> = {
  detection_timeout: '分岐先のClaude Codeを期限内に検知できませんでした。',
  readiness_timeout: '分岐先の準備が期限内に完了しませんでした。',
  agent_changed: '分岐先のエージェントが変わりました。',
  wrong_engine: '分岐先で別のエージェントが検知されました。',
  child_changed: '分岐先の実行が変わりました。',
  authentication_lost: '分岐先を確認するセッションの認証が失効しました。',
  capacity: '分岐状況の確認枠が埋まっています。',
  server_stopping: 'サーバーの停止により分岐先を確認できません。',
};

export function forkProgressMessage(progress: ForkProgress): string {
  switch (progress.status) {
    case 'failed': return failures[progress.reason];
    case 'detecting': return '分岐先でClaude Codeの起動を確認しています。';
    case 'detected': return '分岐先のClaude Codeが起動しました。準備完了を待っています。';
    case 'awaiting_input': return '分岐先の端末で確認入力を待っています。';
    case 'ready': return '分岐先の準備が完了しました。';
  }
}

export const forkUnknown = '分岐の結果を確認できませんでした。端末の一覧を確認してください。';
