#!/usr/bin/env python3
"""Validate inventory structure and exact synthetic input provenance; no reference execution."""
from pathlib import Path
import json
import hashlib
import sys

if not __debug__:
    raise SystemExit('compat validation requires assertions enabled')

root = Path(sys.argv[1] if len(sys.argv) > 1 else 'fixtures/contracts')
manifest = json.loads((root / 'manifest.json').read_text())
rows = json.loads((root / 'inventory.json').read_text())
cases = [json.loads(line) for line in (root / 'rpc-params.ndjson').read_text().splitlines()]
required = {'id', 'transport', 'method_or_path', 'source', 'request_fixture', 'response_fixture',
            'error_fixtures', 'events', 'auth_scope', 'owner', 'os', 'stage', 'status'}
inputs = {'null': None, 'array': [], 'empty': {}, 'ids': {
    'workspaceId': '00000000-0000-4000-8000-000000000001',
    'tabId': '00000000-0000-4000-8000-000000000002',
    'paneId': '00000000-0000-4000-8000-000000000003',
    'machineId': '00000000-0000-4000-8000-000000000004', 'name': 'synthetic'}}
assert manifest['inputs'] == inputs
assert manifest['schemaVersion'] == 1
assert len({r['id'] for r in rows}) == len(rows)
ws_rows = [r for r in rows if r['transport'] == 'ws-json']
assert len(ws_rows) == manifest['wsMethods'] == 285
assert manifest['entryCounts'] == {kind: sum(r['transport'] == kind for r in rows) for kind in {r['transport'] for r in rows}}
assert len(cases) == manifest['paramsCases'] == manifest['wsMethods'] * 4
assert len({c['caseId'] for c in cases}) == len(cases)
sources = {s['path']: s['sha256'] for s in manifest['sources']}
assert len(sources) == len(manifest['sources'])
by_method = {r['method_or_path']: r for r in ws_rows}
repo = Path(__file__).resolve().parents[2]
expected_evidence = {
    'binary-frame': ('fixtures/binary-frames.json', '.aidev/works/20261114-binary-frame-compat/test-result.md'),
    'extension-lines': ('fixtures/extension-lines.json', '.aidev/works/20261114-extension-line-codec/test-result.md'),
    'extension-process': ('fixtures/process/echo.mjs', '.aidev/works/20261114-extension-process-transport/test-result.md'),
    'extension-launch': ('fixtures/extensions/launch-environment.json', '.aidev/works/20261114-extension-launch-preparation/test-result.md'),
    'extension-flow': ('fixtures/extensions/flow-control.json', '.aidev/works/20261114-extension-flow-control/test-result.md')}
assert {e['id'] for e in manifest['localEvidence']} == set(expected_evidence)
assert len(manifest['localEvidence']) == len(expected_evidence)
local_sources = {e['path'] for e in manifest['localEvidence']}
evidence_rows = [r for r in rows if r['transport'] == 'migration-evidence']
assert {r['id'] for r in evidence_rows} == {'evidence:' + key for key in expected_evidence}
assert len(evidence_rows) == len(expected_evidence)
for evidence in manifest['localEvidence']:
    assert (evidence['path'], evidence['report']) == expected_evidence[evidence['id']]
    assert hashlib.sha256((repo / evidence['path']).read_bytes()).hexdigest() == evidence['sha256']
    assert hashlib.sha256((repo / evidence['report']).read_bytes()).hexdigest() == evidence['reportSha256']
for row in rows:
    assert required <= row.keys()
    assert row['source']['file'] in (sources.keys() | local_sources) and row['source']['line'] > 0
    if row['transport'] == 'ws-json':
        assert row['status'] in {'captured', 'blocked'}
        assert row['request_fixture'] == 'rpc-params.ndjson#rpc:' + row['method_or_path']
        assert row['response_fixture'] is None and row['auth_scope'] is None and row['events'] is None
        assert row['coverage']['response'] == row['coverage']['auth_scope'] == row['coverage']['events'] == 'unmapped'
    elif row['transport'] == 'migration-evidence':
        assert row['status'] == 'verified' and row['source']['file'] in local_sources
        evidence_id = row['id'].removeprefix('evidence:')
        assert evidence_id in expected_evidence and row['id'] == 'evidence:' + evidence_id
        assert (row['source']['file'], row['evidenceReport']) == expected_evidence[evidence_id]
        assert row['request_fixture'] == expected_evidence[evidence_id][0]
        assert row['method_or_path'] == evidence_id
    else:
        assert row['status'] == 'unmapped'
        assert row['request_fixture'] is None and row['response_fixture'] is None
        assert row['auth_scope'] is None and row['events'] is None
        assert row['discovery']
for case in cases:
    assert {'schemaVersion', 'sourceCommit', 'sourceFileSha256', 'oracleRuntime', 'caseId',
            'request', 'expected', 'normalization', 'limitations'} <= case.keys()
    assert case['schemaVersion'] == 1 and case['sourceCommit'] == manifest['sourceCommit']
    assert case['oracleRuntime'] == manifest['oracleRuntime']
    method = case['request']['method']
    assert method in by_method
    kind = case['caseId'].removeprefix('rpc:' + method + ':')
    assert kind in manifest['inputs']
    assert case['request']['params'] == manifest['inputs'][kind]
    assert case['sourceFileSha256'] == sources[by_method[method]['source']['file']]
    assert case['normalization'] == [] and case['limitations']
    expected = case['expected']
    assert isinstance(expected, dict)
    if expected.get('blocked') is True:
        assert set(expected) == {'blocked', 'reason'} and isinstance(expected['reason'], str)
    else:
        assert type(expected.get('success')) is bool
        if expected['success']:
            assert set(expected) == {'success', 'data'}
        else:
            assert set(expected) == {'success', 'issues'} and isinstance(expected['issues'], list)
            assert expected['issues']
            for issue in expected['issues']:
                assert set(issue) == {'code', 'path', 'message'}
                assert isinstance(issue['code'], str) and isinstance(issue['path'], list)
                assert isinstance(issue['message'], str)
for row in ws_rows:
    blocked = any(c['expected'].get('blocked') is True for c in cases if c['request']['method'] == row['method_or_path'])
    assert (row['status'] == 'blocked') == blocked
print(f'contracts: structure/manifest links/synthetic inputs passed ({len(rows)} rows, {len(cases)} cases)')
