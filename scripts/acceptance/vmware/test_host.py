"""Harness regression tests with inert local fixtures; never VMware acceptance results."""
import hashlib
from io import BytesIO
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import host


class HarnessTests(unittest.TestCase):
    def test_vmx_whitelist_excludes_encryption_material(self):
        with tempfile.TemporaryDirectory() as directory:
            vmx = Path(directory) / 'test.vmx'
            vmx.write_text('displayName = "fixture"\nencryption.keySafe = "DO-NOT-EXPORT"\n'
                           'nvram = "SECRET-PATH"\nuuid.bios = "56 4d a9 d2 59 53 88 e8-19 b2 75 0f 82 70 f5 46"\n', encoding='utf8')
            result = host.vmx_metadata(vmx)
            self.assertTrue(result['encryptionFieldsPresent'])
            self.assertEqual(result['guestUuid'], 'd2a94d56-5359-e888-19b2-750f8270f546')
            self.assertNotIn('DO-NOT-EXPORT', json.dumps(result))
            self.assertNotIn('SECRET-PATH', json.dumps(result))

    def test_vmrun_never_passes_credentials_or_other_vm(self):
        cfg = {'vmrun': 'vmrun.exe', 'vmx': r'D:\authorized.vmx', 'timeoutSeconds': 2}
        response = subprocess.CompletedProcess([], 1, b'Error: password required', b'')
        with patch('host.subprocess.run', return_value=response) as run:
            result = host.vmrun(cfg, 'checkToolsState')
        self.assertEqual(result['status'], 'BLOCKED_CREDENTIAL')
        self.assertEqual(run.call_args.args[0], ['vmrun.exe', '-T', 'ws', 'checkToolsState', cfg['vmx']])
        self.assertEqual(run.call_args.kwargs['stdin'], subprocess.DEVNULL)
        with self.assertRaises(ValueError):
            host.vmrun(cfg, 'deleteVM')

    def test_global_vm_list_only_reports_selected_vm(self):
        cfg = {'vmrun': 'vmrun.exe', 'vmx': r'D:\authorized.vmx', 'timeoutSeconds': 2}
        response = subprocess.CompletedProcess([], 0, b'Total running VMs: 2\nD:\\authorized.vmx\nD:\\private-other.vmx', b'')
        with patch('host.subprocess.run', return_value=response):
            result = host.vmrun(cfg, 'list')
        self.assertEqual(result['result'], {'selectedVmRunning': True})
        self.assertNotIn('private-other', json.dumps(result))

    def test_timeout_is_not_pass(self):
        cfg = {'vmrun': 'vmrun.exe', 'vmx': 'fixture.vmx', 'timeoutSeconds': 1}
        with patch('host.subprocess.run', side_effect=subprocess.TimeoutExpired([], 1)):
            result = host.vmrun(cfg, 'checkToolsState')
        self.assertEqual(result['status'], 'BLOCKED_ENVIRONMENT')

    def test_utf8_vm_paths_and_localized_authentication_error(self):
        cfg = {'vmrun': 'vmrun.exe', 'vmx': 'D:\\专用虚拟机\\Windows.vmx', 'timeoutSeconds': 1}
        response = subprocess.CompletedProcess([], 0, ('Total running VMs: 1\n'+cfg['vmx']).encode('utf8'), b'')
        with patch('host.subprocess.run', return_value=response):
            self.assertTrue(host.vmrun(cfg, 'list')['result']['selectedVmRunning'])
        response = subprocess.CompletedProcess([], 1, '此操作需要输入密码'.encode('utf8'), b'')
        with patch('host.subprocess.run', return_value=response):
            self.assertEqual(host.vmrun(cfg, 'checkToolsState')['status'], 'BLOCKED_CREDENTIAL')

    def test_evidence_rejects_traversal_duplicates_symlinks(self):
        for names in [('..\\bad.json',), ('../bad.json',), ('/bad.json',), ('one.json', 'ONE.json'), ('a:bad.json',)]:
            buffer = BytesIO()
            with zipfile.ZipFile(buffer, 'w') as archive:
                for name in names:
                    archive.writestr(name, '{}')
            with zipfile.ZipFile(buffer) as archive, self.assertRaises(ValueError):
                host.safe_members(archive)
        buffer = BytesIO()
        with zipfile.ZipFile(buffer, 'w') as archive:
            info = zipfile.ZipInfo('link.json')
            info.external_attr = 0o120777 << 16
            archive.writestr(info, 'elsewhere')
        with zipfile.ZipFile(buffer) as archive, self.assertRaises(ValueError):
            host.safe_members(archive)

    def test_restore_rejects_unconfirmed_baseline_and_modified_evidence(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            run_id = 'a' * 32
            imported = root / 'runs' / run_id / 'import-fixture'
            imported.mkdir(parents=True)
            result = imported / 'results.json'
            result.write_text('{}')
            receipt = imported / 'host-receipt.json'
            host.write_json(receipt, {'guestUuid': 'fixture', 'status': 'PASS', 'runId': run_id,
                            'files': [{'path': result.name, 'bytes': 2, 'sha256': host.digest(result)}]})
            baseline = root / 'baseline.json'
            cfg = {'guestUuid': 'fixture', 'snapshot': 'Clean-Windows', 'evidenceRoot': str(root)}
            host.write_json(baseline, {'guestUuid': 'fixture', 'snapshot': 'Clean-Windows', 'cleanBaseline': True, 'confirmedByOwner': False})
            with self.assertRaises(ValueError):
                host.restore_plan(cfg, baseline, receipt)
            baseline.write_text(json.dumps({'guestUuid': 'fixture', 'snapshot': 'Clean-Windows', 'cleanBaseline': True, 'confirmedByOwner': True}))
            result.write_text('changed')
            with self.assertRaises(ValueError):
                host.restore_plan(cfg, baseline, receipt)

    def test_evidence_import_checks_run_uuid_and_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            run_id = 'b' * 32
            run = root / 'runs' / run_id
            (run / 'input').mkdir(parents=True)
            host.write_json(run / 'input/input.json', {'runId': run_id})
            data = json.dumps({'runId': run_id, 'tests': [{'status': 'NOT_TESTED'}]}).encode()
            manifest = {'format': 'tsukimi.r5.evidence.v1', 'runId': run_id, 'guestUuid': 'fixture',
                        'inputSha256': host.digest(run / 'input/input.json'),
                        'files': [{'path': 'results.json', 'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}]}
            archive = root / 'evidence.zip'
            with zipfile.ZipFile(archive, 'w') as zipped:
                zipped.writestr('results.json', data)
                zipped.writestr('evidence.json', json.dumps(manifest))
            cfg = {'evidenceRoot': str(root), 'guestUuid': 'fixture'}
            with patch('builtins.print'):
                host.import_evidence(cfg, run_id, archive, host.digest(archive))
            self.assertEqual(len(list(run.glob('import-*/host-receipt.json'))), 1)
            with self.assertRaises(ValueError):
                host.import_evidence({**cfg, 'guestUuid': 'wrong-vm'}, run_id, archive, host.digest(archive))
            with self.assertRaises(ValueError):
                host.import_evidence(cfg, run_id, archive, '0' * 64)


if __name__ == '__main__':
    unittest.main()
