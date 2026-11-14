import assert from 'node:assert/strict';
import { createInterface } from 'node:readline';
for (const key of ['SODACTL_URL','SODACTL_TOKEN','SODA_PANE_ID','SODA_AGENT_REPORT_SOCKET','SODA_PANE_SOCKET','SODA_SESSION','SODA_HANDOFF_NONCE','SODA_ACTIVE_WORKSPACE_ID','SODA_ACTIVE_TAB_ID','SODA_ACTIVE_PANE_ID','SODA_ACTIVE_PANE_CWD','SODA_COMMAND_ID']) {
  assert.equal(process.env[key], undefined, 'stale capability present');
}
for (const [key,value] of Object.entries({SODA_EXTENSION_ID:'fixture.extension',SODA_EXTENSION_SCOPE:'project',SODA_EXTENSION_RUN_ID:'00000000-0000-4000-8000-000000000001',SODA_SERVER_URL:'http://127.0.0.1:4000',API_KEY:'synthetic-custom'})) {
  // Boolean assertion deliberately avoids printing environment contents on failure.
  assert.ok(process.env[key] === value, 'incorrect environment');
}
assert.ok(process.env.SODA_PROJECT_ROOT === process.cwd(), 'incorrect cwd/root');
assert.ok(process.argv[2] === 'space ; $(literal) 操舵室', 'incorrect argv');
process.stderr.write('fixture diagnostic\n');
process.stdout.write('{"ready":"environment"}\n{"envOk":true}\n');
for await (const line of createInterface({input:process.stdin,crlfDelay:Infinity})) {
  process.stdout.write(line+'\n');
}
