"""Regression: a staging engine whose long-path fix is missing cannot be marked eligible."""
import os
from pathlib import Path
import subprocess
import unittest

import build_portable as builder
import test_builder_publication as fixture

APP='urn:schemas-microsoft-com:asm.v3'
LS='http://schemas.microsoft.com/SMI/2016/WindowsSettings'
MANIFEST='''<?xml version="1.0" encoding="UTF-8"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" name="Course.LengthFixture"/>
  <application xmlns="{app}">
    <windowsSettings xmlns:x="{feature_ns}">{payload}</windowsSettings>
  </application>
</assembly>
'''

@unittest.skipUnless(os.name=='nt','Windows executable resources')
class EngineReleaseGateTests(unittest.TestCase):
    # The base builder suite runs on its own. Here reuse only the setup and compiler.
    def setUp(self):
        fixture.BuilderPublicationTests.setUp(self)
        self.payloads=self.stage/'engines'
        self.payloads.mkdir()
        self.real_run=subprocess.Popen
        self.args.require_long_path_engine=True

    hash=staticmethod(fixture.BuilderPublicationTests.hash)
    put=staticmethod(fixture.BuilderPublicationTests.put)
    compiler=fixture.BuilderPublicationTests.compiler

    def stage_probe(self,mode):
        cs=self.payloads/'fixture.cs'
        sentinel=self.payloads/'started.txt'
        # Detect if a checker erroneously launches this program. The test only
        # contains an isolated sentinel path and cannot touch user data.
        path=str(sentinel).replace('"','""')
        cs.write_text('static class P { static int Main() { System.IO.File.WriteAllText(@"'+path+'","started"); return 9; }}',encoding='utf8')
        compiler=Path(os.environ['SystemRoot'])/'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
        exe=self.args.native/'course2md.exe'
        cmd=[str(compiler),'/nologo','/target:exe','/platform:x64','/out:'+str(exe),str(cs)]
        if mode!='missing':
            settings={'yes':(LS,'<x:longPathAware>true</x:longPathAware>'),
                      'false':(LS,'<x:longPathAware>false</x:longPathAware>'),
                      'wrong-namespace':('urn:course:fixture','<x:longPathAware>true</x:longPathAware>')}
            ns,e=settings[mode]
            manifest=self.payloads/'fixture.manifest'
            manifest.write_text(MANIFEST.format(app=APP,feature_ns=ns,payload=e),encoding='utf8')
            cmd.append('/win32manifest:'+str(manifest))
        with self.real_run(cmd,cwd=self.payloads,creationflags=subprocess.CREATE_NO_WINDOW,
                           stdout=subprocess.PIPE,stderr=subprocess.STDOUT) as process:
            stdout,_=process.communicate(timeout=20)
            self.assertEqual(process.returncode,0,stdout.decode('utf8',errors='replace'))
        self.assertTrue(exe.exists())
        return sentinel

    def test_release_mode_missing_manifest_is_rejected(self):
        sentinel=self.stage_probe('missing')
        with self.assertRaisesRegex(ValueError,'longPathAware'):
            builder.build(self.args)
        self.assertFalse(sentinel.exists())
        self.assertFalse(self.args.out.exists())
        self.csc.assert_not_called()

    def test_release_mode_false_or_wrong_namespace_is_rejected(self):
        for mode in ('false','wrong-namespace'):
            with self.subTest(manifest=mode):
                sentinel=self.stage_probe(mode)
                with self.assertRaisesRegex(ValueError,'longPathAware'):
                    builder.build(self.args)
                self.assertFalse(sentinel.exists())
                self.assertEqual(list(self.dest.iterdir()),[])
        self.csc.assert_not_called()

    def test_release_mode_accepts_staged_manifest_without_running_probe(self):
        sentinel=self.stage_probe('yes')
        builder.build(self.args)
        self.assertFalse(sentinel.exists())
        self.assertTrue(self.args.out.is_file())
        self.assertTrue(self.stamp.is_file())

    def test_private_qa_mode_can_keep_prior_engine_but_is_not_a_release_check(self):
        sentinel=self.stage_probe('missing')
        self.args.require_long_path_engine=False
        builder.build(self.args)
        self.assertFalse(sentinel.exists())
        self.assertTrue(self.args.out.is_file())


if __name__=='__main__':
    unittest.main(verbosity=2)
