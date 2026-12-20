"""Private Windows builder tests, using only payload markers and temporary outputs."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import zipfile

import build_portable as builder
import package_checks as checks

WINDOWS = Path(__file__).resolve().parent


@unittest.skipUnless(os.name == 'nt','Exercise the Windows publishing semantics')
class BuilderPublicationTests(unittest.TestCase):
    def setUp(self):
        b=tempfile.TemporaryDirectory(prefix='pub-')
        self.addCleanup(b.cleanup)
        self.stage=Path(b.name)
        self.src=self.stage/'source'
        self.dest=self.stage/'output'
        self.dest.mkdir()
        self.args=SimpleNamespace(native=self.stage/'native',runtime=self.stage/'runtime',out=self.dest/'课程.zip')
        self.stamp=self.args.out.with_suffix('.zip.sha256')
        self.rootpatch=patch.object(builder,'ROOT',self.src)
        self.rootpatch.start()
        self.addCleanup(self.rootpatch.stop)
        self.fake_csc=patch.object(subprocess,'run',side_effect=self.compiler)
        self.csc=self.fake_csc.start()
        self.addCleanup(self.fake_csc.stop)
        files=(*builder.REQUIRED,*checks.PYTHON_SSL.keys())
        for name in files:
            self.put(self.args.runtime/name,name.encode('utf8'))
        self.runtime={name:self.hash(self.args.runtime/name) for name in files}
        self.put(self.src/'tools/windows/runtime.lock',
                 ''.join(f'{self.runtime[n]}  {n}\n' for n in files).encode('utf8'))
        sslpatch=patch.object(checks,'PYTHON_SSL',{name:self.runtime[name] for name in checks.PYTHON_SSL})
        sslpatch.start()
        self.addCleanup(sslpatch.stop)
        for name in ('course2md.exe','course2md-desktop.exe','LICENSE','LICENSE-lucide-icons',
               'LICENSE-material-icons','design-licenses/simple-icons.txt','design-licenses/nord.txt',
               'design-licenses/tokyo-night.txt','design-licenses/catppuccin.txt'):
            self.put(self.args.native/name,b'marker')
        for name in ('LICENSE','NOTICE.md','THIRD_PARTY_NOTICES.md','03_工具/项目管理/storage.py',
                     'tools/windows/QUICKSTART.txt','tools/windows/PortableLauncher.cs'):
            self.put(self.src/name,b'marker')
        for name in ('study.py','math_render.py','math-render.cjs','prompt43.txt','task.txt',
                     'vendor/katex/LICENSE','vendor/katex/package.json','vendor/katex/provenance.json',
                     'vendor/katex/dist/katex.js','vendor/katex/dist/katex.min.css',
                     *(f'vendor/katex/dist/fonts/KaTeX_Test{i}-Regular.woff2' for i in range(20))):
            self.put(self.src/builder.STUDY/name,b'marker')

    @staticmethod
    def hash(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    @staticmethod
    def put(path,data):
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_bytes(data)

    def compiler(self,args,**kwargs):
        target=next(a[5:] for a in args if a.startswith('/out:'))
        self.put(Path(target),b'synthetic launcher')
        return subprocess.CompletedProcess(args,0)

    def test_success_output_and_checksum_agree(self):
        builder.build(self.args)
        self.assertEqual(self.stamp.read_text(encoding='utf8'),self.hash(self.args.out)+'  '+self.args.out.name+'\n')
        with zipfile.ZipFile(self.args.out) as z:
            self.assertEqual(checks.audit(z,self.runtime),len(z.namelist())-1)
        self.assertEqual(set(self.dest.iterdir()),{self.args.out,self.stamp})

    def test_preexisting_checksum_never_overwritten_or_archived(self):
        self.put(self.stamp,b'saved checksum')
        with self.assertRaises(ValueError):
            builder.build(self.args)
        self.assertEqual(self.stamp.read_bytes(),b'saved checksum')
        self.assertFalse(self.args.out.exists())
        self.csc.assert_not_called()

    def test_preexisting_checksum_directory_should_stop_before_publishing_archive(self):
        self.stamp.mkdir()
        with self.assertRaises((ValueError,OSError)):
            builder.build(self.args)
        self.assertFalse(self.args.out.exists())
        self.assertTrue(self.stamp.is_dir())
        self.csc.assert_not_called()

    def test_hash_failure_never_leaves_a_publication(self):
        digest=builder.digest
        def broken_archive_digest(path):
            if path.suffix=='.zip':
                raise OSError('mock archive read failure')
            return digest(path)
        with patch.object(builder,'digest',side_effect=broken_archive_digest):
            with self.assertRaisesRegex(OSError,'mock archive read failure'):
                builder.build(self.args)
        self.assertEqual(list(self.dest.iterdir()),[])

    def test_archive_created_after_preflight_is_preserved_own_checksum_cleaned(self):
        def late_compiler(*args,**kwargs):
            self.put(self.args.out,b'other run owns this name')
            return self.compiler(*args,**kwargs)
        self.csc.side_effect=late_compiler
        with self.assertRaises((OSError,ValueError)):
            builder.build(self.args)
        self.assertEqual(self.args.out.read_bytes(),b'other run owns this name')
        self.assertFalse(self.stamp.exists())

    def test_checksum_created_after_preflight_is_also_preserved(self):
        def late_compiler(*args,**kwargs):
            self.put(self.stamp,b'other run owns this checksum')
            return self.compiler(*args,**kwargs)
        self.csc.side_effect=late_compiler
        with self.assertRaises((OSError,ValueError)):
            builder.build(self.args)
        self.assertEqual(self.stamp.read_bytes(),b'other run owns this checksum')
        self.assertFalse(self.args.out.exists())


if __name__=='__main__':
    unittest.main(verbosity=2)
