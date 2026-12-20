"""Offline contract: no program in the supplied file ever needs to run."""
import hashlib, subprocess, sys, tempfile, unittest, zipfile
from pathlib import Path
from unittest.mock import patch
import package_checks as checks

def sha(content):
    return hashlib.sha256(content).hexdigest()

class PackageTests(unittest.TestCase):
    def setUp(self):
        self.work = tempfile.TemporaryDirectory()
        self.addCleanup(self.work.cleanup)
        self.path = Path(self.work.name) / '练习 02.zip'
        self.sample = {name: b'example' for name in checks.ESSENTIAL}
        self.sample[checks.NOTICE] = checks.LICENSE_SOURCE.read_bytes()
        self.runtime = {name:sha(name.encode()) for name in checks.PYTHON_SSL}
        self.sample.update({name:name.encode() for name in checks.PYTHON_SSL})
        self.sample['licenses/NOTICE.md'] = b'MIT'
        self.mock = patch.object(checks,'PYTHON_SSL',self.runtime)
        self.mock.start()
        self.addCleanup(self.mock.stop)

    def make(self, extra=None, skip=None, replace=None):
        with zipfile.ZipFile(self.path,'w') as z:
            rows = []
            for name,content in self.sample.items():
                if not skip or name != skip:
                    z.writestr(name,(replace or {}).get(name,content))
                rows.append(sha(content)+'  '+name+'\n')
            z.writestr('SHA256SUMS.txt',''.join(rows))
            if extra:
                z.writestr(extra,b'extra')
        self.path.with_suffix('.zip.sha256').write_text(sha(self.path.read_bytes())+'  '+self.path.name+'\n',encoding='utf8')

    def test_complete(self):
        self.make()
        self.assertEqual(checks.inspect_zip(self.path,self.runtime),len(self.sample))
        self.assertEqual(len(list(self.path.parent.iterdir())),2)
    def test_missing_notice(self):
        del self.sample[checks.NOTICE]
        self.make()
        with self.assertRaisesRegex(ValueError,'OpenSSL'):
            checks.inspect_zip(self.path,self.runtime)
    def test_changed_notice_with_fresh_manifest(self):
        self.sample[checks.NOTICE] = b'placeholder'
        self.make()
        with self.assertRaisesRegex(ValueError,'OpenSSL'):
            checks.inspect_zip(self.path,self.runtime)
    def test_missing_dll(self):
        del self.sample[next(iter(self.runtime))]
        self.make()
        with self.assertRaisesRegex(ValueError,'OpenSSL'):
            checks.inspect_zip(self.path,self.runtime)
    def test_changed_component_with_fresh_manifest(self):
        self.sample[next(iter(self.runtime))] = b'new component'
        self.make()
        with self.assertRaisesRegex(ValueError,'OpenSSL'):
            checks.inspect_zip(self.path,self.runtime)
    def test_unknown_runtime_record(self):
        self.make()
        with self.assertRaisesRegex(ValueError,'runtime.lock'):
            checks.inspect_zip(self.path,{**self.runtime,'unused-runtime':sha(b'example')})
    def test_bad_checksum(self):
        self.make()
        self.path.with_suffix('.zip.sha256').write_text('a'*64,encoding='utf8')
        with self.assertRaisesRegex(ValueError,'SHA-256'):
            checks.inspect_zip(self.path,self.runtime)
    def test_missing_archive_file(self):
        self.make(skip='licenses/NOTICE.md')
        with self.assertRaisesRegex(ValueError,'清单'):
            checks.inspect_zip(self.path,self.runtime)
    def test_unknown_file(self):
        self.make(extra='forgotten.txt')
        with self.assertRaisesRegex(ValueError,'清单'):
            checks.inspect_zip(self.path,self.runtime)
    def test_changed_file(self):
        self.make(replace={'licenses/NOTICE.md':b'changed'})
        with self.assertRaisesRegex(ValueError,'校验'):
            checks.inspect_zip(self.path,self.runtime)
    def test_missing_main(self):
        del self.sample['启动课程学习助手.exe']
        self.make()
        with self.assertRaisesRegex(ValueError,'入口'):
            checks.inspect_zip(self.path,self.runtime)
    def test_missing_media(self):
        del self.sample['01_软件/course2md/runtime/media/ffprobe.exe']
        self.make()
        with self.assertRaisesRegex(ValueError,'入口'):
            checks.inspect_zip(self.path,self.runtime)
    def test_conflicting_entry(self):
        self.make(extra='licenses/NOTICE.MD')
        with self.assertRaisesRegex(ValueError,'重复'):
            checks.inspect_zip(self.path,self.runtime)
    def test_private_directory(self):
        self.sample['04_配置/config.toml'] = b'private'
        self.make()
        with self.assertRaisesRegex(ValueError,'配置'):
            checks.inspect_zip(self.path,self.runtime)
    def test_model_not_allowed(self):
        self.sample['models/Qwen.gguf'] = b'not model'
        self.make()
        with self.assertRaisesRegex(ValueError,'模型'):
            checks.inspect_zip(self.path,self.runtime)
    def test_negative_case_from_real_cli_no_expand(self):
        self.make(extra='forgotten.txt')
        result = subprocess.run([sys.executable, '-O', '-B', '-X','utf8',str(Path(__file__).with_name('smoke_portable.py')),str(self.path),'--inspect-only'],capture_output=True)
        self.assertNotEqual(result.returncode,0)
        self.assertIn('清单',result.stderr.decode('utf8'))
        self.assertEqual(len(list(self.path.parent.iterdir())),2)

if __name__=='__main__':
    unittest.main(verbosity=2)
