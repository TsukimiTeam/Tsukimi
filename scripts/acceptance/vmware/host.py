"""Internal VMware acceptance harness. No passwords, credential lookup or implicit restores."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import subprocess
import sys
import uuid
import zipfile

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
STATUSES = {'PASS', 'FAIL', 'NOT_TESTED', 'BLOCKED_ENVIRONMENT', 'BLOCKED_CREDENTIAL',
            'BLOCKED_MANUAL', 'BLOCKED_SIGNING', 'NOT_IMPLEMENTED', 'PARTIAL', 'NOT_APPLICABLE'}
FIELDS = {'vmrun', 'vmx', 'vmName', 'guestUuid', 'snapshot', 'guestUser', 'guestRoot',
          'evidenceRoot', 'transport', 'timeoutSeconds'}
VMX_FIELDS = re.compile(r'^(displayName|guestOS|virtualHW.version|numvcpus|cpuid.coresPerSocket|memsize|'
                        r'firmware|uefi.secureBoot.enabled|vtpm.present|uuid.bios|'
                        r'ethernet\d+\.(present|connectionType|vnet)|'
                        r'(?:nvme|scsi|sata|ide)\d+(?::\d+)?\.(present|fileName|deviceType))$')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def now():
    return datetime.now(timezone.utc).isoformat()


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def normal(path, exists=True):
    path = Path(os.path.abspath(path))
    for item in [path, *path.parents]:
        if item.exists() or item.is_symlink():
            info = item.lstat()
            require(not item.is_symlink() and not getattr(info, 'st_file_attributes', 0) & 0x400,
                    'Reparse points are not accepted')
    if exists:
        info = path.stat()
        require(path.is_dir() or (stat.S_ISREG(info.st_mode) and info.st_nlink == 1),
                'Expected a single-link normal file')
    return path


def read_json(path):
    path = normal(path)
    require(path.stat().st_size <= 8 << 20, 'JSON exceeds budget')
    return json.loads(path.read_text(encoding='utf-8-sig'))


def write_json(path, value):
    path = normal(path, False)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('x', encoding='utf-8', newline='\n') as stream:
        json.dump(value, stream, ensure_ascii=False, indent=2)
        stream.write('\n')


def config(path):
    cfg = read_json(path)
    require(set(cfg) == FIELDS, 'Use only the documented non-secret config fields')
    require(cfg['transport'] == 'manual', 'Only manual transport is currently qualified; SSH requires separate authorization')
    require(1 <= cfg['timeoutSeconds'] <= 120, 'Invalid timeout')
    require(normal(cfg['vmrun']).name.lower() == 'vmrun.exe', 'Select VMware vmrun.exe')
    vmx = normal(cfg['vmx'])
    require(vmx.suffix.lower() == '.vmx', 'Expected the authorized VMX file')
    metadata = vmx_metadata(vmx)
    require(metadata['settings'].get('displayName') == cfg['vmName'], 'Configured VM identity differs')
    require(metadata['guestUuid'].lower() == cfg['guestUuid'].lower(), 'Configured VM UUID differs')
    destination = normal(ROOT / cfg['evidenceRoot'], False)
    require(destination.is_relative_to(ROOT / 'target') or
            destination.is_relative_to(ROOT / 'docs/internal/phase10-r5-test-evidence'),
            'Evidence must stay in an ignored workspace evidence directory')
    cfg['evidenceRoot'] = str(destination)
    return cfg


def vmx_metadata(path):
    settings = {}
    encrypted = False
    # Never retain or serialize unselected encryption fields.
    for line in path.read_text(encoding='utf-8', errors='replace').splitlines():
        match = re.match(r'^\s*([^= ]+)\s*=\s*"(.*)"\s*$', line)
        if not match:
            continue
        key, value = match.groups()
        encrypted |= key.startswith('encryption.')
        if VMX_FIELDS.fullmatch(key):
            # Only disk/ISO base names, not host personal paths.
            settings[key] = value.replace('\\', '/').rsplit('/', 1)[-1] if key.endswith('.fileName') else value
    raw_uuid = settings.pop('uuid.bios', '').replace(' ', '').replace('-', '')
    guest_uuid = str(uuid.UUID(bytes_le=bytes.fromhex(raw_uuid))) if len(raw_uuid) == 32 else ''
    return {'settings': settings, 'encryptionFieldsPresent': encrypted, 'guestUuid': guest_uuid}


def vmrun(cfg, operation, *parameters):
    require(operation in {'list', 'checkToolsState', 'listSnapshots', 'getGuestIPAddress'},
            'Only bounded read-only VMware queries are allowed here')
    args = [cfg['vmrun'], '-T', 'ws', operation]
    if operation != 'list':
        args.append(cfg['vmx'])
    args.extend(parameters)
    start = now()
    try:
        run = subprocess.run(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                             timeout=cfg['timeoutSeconds'], creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        # Current Workstation emits UTF-8; older installations may use the ANSI codepage.
        raw = run.stdout + run.stderr
        try:
            output = raw.decode('utf8').strip()
        except UnicodeDecodeError:
            output = raw.decode('mbcs' if os.name == 'nt' else 'utf8', errors='replace').strip()
        auth = re.search(r'password|密码|密碼', output, re.I)
        status = 'PASS' if run.returncode == 0 else 'BLOCKED_CREDENTIAL' if auth else 'FAIL'
        # The list is global, but only the selected VM's status leaves this function.
        if operation == 'list':
            output = {'selectedVmRunning': any(line.strip().casefold() == cfg['vmx'].casefold()
                                               for line in output.splitlines())} if run.returncode == 0 else 'List failed'
        elif auth:
            output = 'VMware requires local interactive authentication; no secret was supplied'
        return {'operation': operation, 'startedAt': start, 'finishedAt': now(), 'status': status,
                'exitCode': run.returncode, 'result': output}
    except subprocess.TimeoutExpired:
        return {'operation': operation, 'startedAt': start, 'finishedAt': now(), 'status': 'BLOCKED_ENVIRONMENT',
                'error': 'TIMEOUT', 'result': 'Only the vmrun query process was terminated; VM state was not reset'}


def discover(cfg):
    evidence = Path(cfg['evidenceRoot']) / ('discovery-' + uuid.uuid4().hex)
    evidence.mkdir(parents=True)
    metadata = vmx_metadata(Path(cfg['vmx']))
    operations = [vmrun(cfg, op) for op in ('list', 'checkToolsState', 'listSnapshots', 'getGuestIPAddress')]
    disks = {drive: shutil.disk_usage(drive)._asdict() for drive in {ROOT.anchor, Path(cfg['vmx']).anchor}}
    report = {'collectedAt': now(), 'vmName': cfg['vmName'], **metadata, 'operations': operations,
              'hostVolumes': disks, 'transport': 'manual', 'baselineConfirmed': False}
    # Snapshot metadata is corroborating evidence only, never a clean-baseline assertion.
    vmsd = Path(cfg['vmx']).with_suffix('.vmsd')
    if vmsd.is_file():
        raw = vmsd.read_bytes()
        codec = 'utf8' if b'.encoding = "UTF-8"' in raw else 'mbcs' if os.name == 'nt' else 'utf8'
        report['snapshotMetadata'] = [line for line in raw.decode(codec, errors='replace').splitlines()
                                      if re.match(r'^snapshot(?:\.numSnapshots|\d+\.(displayName|numDisks|createTimeHigh|createTimeLow))\s*=', line)]
    write_json(evidence / 'environment.json', report)
    print(json.dumps({'evidence': str(evidence), 'operations': operations}, ensure_ascii=False))


def prepare(cfg, artifacts):
    run_id = uuid.uuid4().hex
    run_dir = Path(cfg['evidenceRoot']) / 'runs' / run_id
    bundle = run_dir / 'input'
    bundle.mkdir(parents=True)
    entries = []
    # No checkout, node_modules, credentials, or developer runtimes enter the guest bundle.
    for source in sorted((HERE / 'guest').glob('*.ps1')):
        target = bundle / source.name
        shutil.copyfile(normal(source), target)
        entries.append({'path': target.name, 'bytes': target.stat().st_size, 'sha256': digest(target), 'role': 'script'})
    for role, source in artifacts.items():
        if not source:
            continue
        source = normal(source)
        require(source.suffix.lower() == ('.zip' if role == 'portable' else '.exe'), 'Unexpected artifact extension')
        require(0 < source.stat().st_size <= 256 << 20, 'Artifact exceeds budget')
        name = role + source.suffix.lower()
        shutil.copyfile(source, bundle / name)
        entries.append({'path': name, 'bytes': source.stat().st_size, 'sha256': digest(bundle / name), 'role': role})
    manifest = {'format': 'tsukimi.r5.input.v1', 'runId': run_id, 'createdAt': now(),
                'guestUuid': cfg['guestUuid'], 'guestUser': cfg['guestUser'], 'vmName': cfg['vmName'],
                'snapshot': cfg['snapshot'], 'files': entries, 'source': 'internal-workspace', 'version': '0.1.0'}
    write_json(bundle / 'input.json', manifest)
    archive = run_dir / 'input.zip'
    with zipfile.ZipFile(archive, 'x', compression=zipfile.ZIP_DEFLATED) as zipped:
        for item in bundle.iterdir():
            zipped.write(item, item.name)
    write_json(run_dir / 'transfer.json', {'runId': run_id, 'sha256': digest(archive), 'bytes': archive.stat().st_size,
                                         'status': 'BLOCKED_MANUAL', 'guestUploadVerified': False})
    print(json.dumps({'runId': run_id, 'bundle': str(archive), 'sha256': digest(archive),
                      'next': 'Copy only this ZIP using the VMware UI, independently compare SHA-256, then run guest/run.ps1'}, ensure_ascii=False))


def safe_members(archive):
    entries = archive.infolist()
    require(0 < len(entries) <= 512 and sum(e.file_size for e in entries) <= 128 << 20, 'Evidence ZIP exceeds budget')
    seen = set()
    for entry in entries:
        path = PurePosixPath(entry.filename)
        require(not path.is_absolute() and not entry.is_dir() and len(path.parts) == 1 and
                re.fullmatch(r'[a-zA-Z0-9_-]+\.(json|png|txt)', entry.filename) and
                not stat.S_ISLNK(entry.external_attr >> 16) and not entry.flag_bits & 1 and
                entry.filename.lower() not in seen, 'Unsafe evidence member')
        seen.add(entry.filename.lower())
    return entries


def import_evidence(cfg, run_id, archive, expected):
    require(re.fullmatch('[a-f0-9]{32}', run_id), 'Invalid run ID')
    archive = normal(archive)
    require(re.fullmatch('[a-fA-F0-9]{64}', expected) and digest(archive).lower() == expected.lower(), 'Evidence transfer hash differs')
    run_dir = normal(Path(cfg['evidenceRoot']) / 'runs' / run_id)
    original = read_json(run_dir / 'input/input.json')
    with zipfile.ZipFile(archive) as zipped:
        entries = safe_members(zipped)
        require('evidence.json' in {e.filename for e in entries}, 'Missing evidence manifest')
        manifest = json.loads(zipped.read('evidence.json').decode('utf-8-sig'))
        require(manifest['format'] == 'tsukimi.r5.evidence.v1' and manifest['runId'] == run_id and
                manifest['guestUuid'].lower() == cfg['guestUuid'].lower() and
                manifest['inputSha256'].lower() == digest(run_dir / 'input/input.json').lower(), 'Evidence belongs to a different VM or run')
        files = manifest['files']
        require(len({f['path'] for f in files}) == len(files) and
                {f['path'] for f in files} == {e.filename for e in entries} - {'evidence.json'}, 'Evidence coverage mismatch')
        for item in files:
            data = zipped.read(item['path'])
            require(len(data) == item['bytes'] and hashlib.sha256(data).hexdigest().lower() == item['sha256'].lower(), 'Evidence content hash differs')
        results = json.loads(zipped.read('results.json').decode('utf-8-sig'))
        require(results['runId'] == original['runId'] and all(r['status'] in STATUSES for r in results['tests']), 'Invalid test results')
        destination = run_dir / ('import-' + uuid.uuid4().hex)
        destination.mkdir()
        for entry in entries:
            with (destination / entry.filename).open('xb') as stream:
                stream.write(zipped.read(entry))
    write_json(destination / 'host-receipt.json', {'runId': run_id, 'guestUuid': cfg['guestUuid'],
               'importedAt': now(), 'archiveSha256': expected.lower(), 'inputSha256': manifest['inputSha256'],
               'files': files, 'status': 'PASS', 'meaning': 'transfer integrity only; not software acceptance'})
    print(json.dumps({'evidence': str(destination), 'tests': results['tests']}, ensure_ascii=False))


def restore_plan(cfg, baseline, receipt):
    baseline_path, receipt_path = normal(baseline), normal(receipt)
    base, rec = read_json(baseline_path), read_json(receipt_path)
    require(base.get('guestUuid') == cfg['guestUuid'] and base.get('snapshot') == cfg['snapshot'] and
            base.get('confirmedByOwner') is True and base.get('cleanBaseline') is True,
            'Snapshot must have an owner-confirmed clean baseline')
    require(rec.get('guestUuid') == cfg['guestUuid'] and rec.get('status') == 'PASS' and
            re.fullmatch('[a-f0-9]{32}', rec.get('runId', '')), 'Missing matching export receipt')
    expected_root = Path(cfg['evidenceRoot']) / 'runs' / rec['runId']
    require(receipt_path.is_relative_to(expected_root), 'Receipt must be stored under this run')
    for item in rec['files']:
        require(re.fullmatch(r'[a-zA-Z0-9_-]+\.(json|png|txt)', item['path']), 'Unsafe receipt path')
        file = normal(receipt_path.parent / item['path'])
        require(file.stat().st_size == item['bytes'] and digest(file).lower() == item['sha256'].lower(), 'Exported evidence changed')
    result = {'status': 'BLOCKED_MANUAL', 'snapshot': cfg['snapshot'], 'guestUuid': cfg['guestUuid'],
              'runId': rec['runId'], 'checkedAt': now(), 'baselineSha256': digest(baseline_path),
              'receiptSha256': digest(receipt_path), 'instructions': [
                  'Confirm this is the latest guest run and no evidence has been added since export.',
                  'Shut down this guest normally. In VMware Snapshot Manager select this exact VM and snapshot.',
                  'After restore recollect environment and compare baseline before running another suite.']}
    # A plan is deliberately not a restore execution receipt.
    write_json(expected_root / ('restore-plan-' + uuid.uuid4().hex + '.json'), result)
    print(json.dumps(result))


def report(cfg, run_id):
    require(re.fullmatch('[a-f0-9]{32}', run_id), 'Invalid run ID')
    root = normal(Path(cfg['evidenceRoot']) / 'runs' / run_id)
    cases = read_json(HERE / 'test-cases.json')
    imports = sorted(root.glob('import-*/host-receipt.json'), key=lambda p: p.stat().st_mtime)
    observations = {}
    if imports:
        receipt = read_json(imports[-1])
        require(receipt['runId'] == run_id and receipt['guestUuid'] == cfg['guestUuid'], 'Wrong receipt')
        for item in receipt['files']:
            require(re.fullmatch(r'[a-zA-Z0-9_-]+\.(json|png|txt)', item['path']), 'Invalid receipt file')
            require(digest(normal(imports[-1].parent / item['path'])).lower() == item['sha256'].lower(), 'Imported evidence changed')
        results = read_json(imports[-1].parent / 'results.json')
        observations = {row['id']: row for row in results['tests']}
        observations['B-download'] = {'id': 'B-download', 'status': 'PASS',
                                      'actual': 'Host verified this VM/run, input manifest and exported evidence bytes'}
    rows = []
    for case in cases:
        observation = observations.pop(case['id'], None)
        rows.append({**case, 'status': observation['status'] if observation else case.get('status', 'NOT_TESTED'),
                     'actual': observation.get('actual') if observation else None})
    rows.extend(observations.values())
    require(all(row['status'] in STATUSES for row in rows), 'Invalid evidence status')
    output = root / ('report-' + uuid.uuid4().hex)
    write_json(output.with_suffix('.json'), {'runId': run_id, 'vmName': cfg['vmName'], 'generatedAt': now(),
                                            'releaseReady': False, 'tests': rows})
    lines = ['# R5 guest acceptance report', '', f'Run: `{run_id}`. No Release Ready determination.', '',
             '| ID | Check | Status |', '| --- | --- | --- |']
    lines.extend(f"| {row['id']} | {row.get('check', row.get('expected', 'Execution'))} | {row['status']} |" for row in rows)
    output.with_suffix('.md').write_text('\n'.join(lines) + '\n', encoding='utf8')
    print(json.dumps({'report': str(output.with_suffix('.md')), 'releaseReady': False}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--config', type=Path, default=HERE / 'config.local.json')
    commands = parser.add_subparsers(dest='action', required=True)
    commands.add_parser('discover')
    p = commands.add_parser('prepare')
    for role in ('portable', 'installer', 'server'):
        p.add_argument('--' + role, type=Path)
    p = commands.add_parser('import-evidence')
    p.add_argument('--run-id', required=True)
    p.add_argument('--archive', required=True, type=Path)
    p.add_argument('--sha256', required=True)
    p = commands.add_parser('restore-plan')
    p.add_argument('--baseline', type=Path, required=True)
    p.add_argument('--receipt', type=Path, required=True)
    p = commands.add_parser('report')
    p.add_argument('--run-id', required=True)
    args = parser.parse_args()
    cfg = config(args.config)
    if args.action == 'discover':
        discover(cfg)
    elif args.action == 'prepare':
        prepare(cfg, {role: getattr(args, role) for role in ('portable', 'installer', 'server')})
    elif args.action == 'import-evidence':
        import_evidence(cfg, args.run_id, args.archive, args.sha256)
    elif args.action == 'restore-plan':
        restore_plan(cfg, args.baseline, args.receipt)
    elif args.action == 'report':
        report(cfg, args.run_id)


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, KeyError, zipfile.BadZipFile) as error:
        # Do not serialize arbitrary external content, config or credentials.
        print(json.dumps({'status': 'FAIL', 'errorType': type(error).__name__, 'message': str(error) if isinstance(error, ValueError) else 'Input or filesystem error; inspect local inputs'}))
        sys.exit(1)
