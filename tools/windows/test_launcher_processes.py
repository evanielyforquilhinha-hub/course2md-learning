"""Windows-only launch integration tests. No real desktop, tools or course records.
A disposable executable pauses at a known production boundary; only our child
can be terminated. An unmodified compiled executable always performs recovery.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
import unittest

HERE = Path(__file__).resolve().parent
SOURCE = HERE / 'PortableLauncher.cs'
CONFIG = Path('04_配置/course2md/config.toml')
STORAGE = Path('04_配置/storage.json')
SETTINGS = Path('03_工具/学习讲义生成器/settings.json')
ESSENTIAL = ('01_软件/当前版/course2md-desktop.exe',
             '01_软件/当前版/course2md.exe',
             '01_软件/course2md/runtime/media/ffmpeg.exe',
             '01_软件/course2md/runtime/media/ffprobe.exe')


@unittest.skipUnless(os.name=='nt','Windows .NET Framework required')
class LauncherProcessTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory(prefix='co-')
        cls.addClassCleanup(temp.cleanup)
        cls.temp = Path(temp.name)
        fixtures = dict(
            after_read='        var locations = Read(storage);',
            after_storage='        if (storageChanged) Save(storage, locations);',
        )
        src = SOURCE.read_text(encoding='utf8')
        cls.bins = {'production': cls.compile('production', src)}
        for fixture, marker in fixtures.items():
            count = src.split('static void Initialize(')[1].split('[STAThread]')[0].count(marker)
            if count != 1:
                raise AssertionError('instrumentation boundary changed: ' + fixture)
            instrument=marker+'''
        // Compile into a test-only executable. No hooks in the shipped code.
        if (Environment.GetEnvironmentVariable("COURSE_QA_PAUSE") == "1") {
            File.WriteAllText("test-child-ready", "paused");
            var watch = Stopwatch.StartNew();
            while (!File.Exists("test-child-release")) {
                if (watch.ElapsedMilliseconds > 18000) Environment.Exit(27);
                System.Threading.Thread.Sleep(15);
            }
        }
'''
            cls.bins[fixture]=cls.compile(fixture,src.replace(marker,instrument,1))

    @classmethod
    def compile(cls,name,source):
        cs = cls.temp / (name+'.cs')
        output = cs.with_suffix('.exe')
        cs.write_bytes(source.encode('utf8'))
        compiler = Path(os.environ['SystemRoot'])/'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
        subprocess.run([str(compiler),'/nologo','/target:winexe','/platform:x64','/optimize+',
            '/codepage:65001','/r:System.Web.Extensions.dll','/r:System.Windows.Forms.dll',
            '/out:'+str(output),str(cs)],check=True,timeout=15,cwd=cls.temp,
            creationflags=subprocess.CREATE_NO_WINDOW)
        return output

    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix='one-',dir=self.temp)
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.initial = self.base/'A 中文文件夹'
        self.initial.mkdir()
        for name in ESSENTIAL:
            path=self.initial/name
            path.parent.mkdir(parents=True,exist_ok=True)
            path.touch()
        for name,exe in self.bins.items():
            shutil.copyfile(exe,self.initial/(name+'.exe'))
        self.processes=[]
        self.addCleanup(self.terminate)

    def terminate(self):
        for p in self.processes:
            if p.poll() is None:
                p.kill()
            p.wait(timeout=5)

    def execute(self,root,exe='production',pause=False):
        proc=subprocess.Popen([str(root/(exe+'.exe')),'--initialize-only'],cwd=root,
            env=dict(os.environ,COURSE_QA_PAUSE='1' if pause else '0'),
            creationflags=subprocess.CREATE_NO_WINDOW)
        self.processes.append(proc)
        return proc

    def wait_for(self,predicate):
        deadline=time.monotonic()+8
        while not predicate():
            self.assertLess(time.monotonic(),deadline,'test boundary did not occur')
            time.sleep(.025)

    def assert_locations(self,root,handout=None):
        with (root/CONFIG).open('rb') as f:
            config=tomllib.load(f)
        output=handout or root/'06_学习讲义'
        settings=json.loads((root/SETTINGS).read_bytes())
        storage=json.loads((root/STORAGE).read_bytes())
        self.assertEqual(Path(config['defaults']['out']),root/'05_课程资料')
        self.assertEqual(config['defaults']['transcript_source'],'subtitle')
        self.assertEqual(Path(settings['portable_root']),root)
        self.assertEqual(Path(settings['outputs_root']),output)
        self.assertEqual(Path(storage['ai_output']),output)
        return settings,storage

    def test_second_windows_process_waits_for_first_read_then_starts(self):
        one=self.execute(self.initial,'after_read',True)
        self.wait_for(lambda:(self.initial/'test-child-ready').is_file())
        self.assertIsNone(one.poll())
        two=self.execute(self.initial,'production')
        premature=None
        try:
            premature=two.wait(timeout=.9)
        except subprocess.TimeoutExpired:
            pass
        (self.initial/'test-child-release').touch()
        self.assertEqual(one.wait(timeout=10),0)
        self.assertEqual(two.wait(timeout=10),0)
        self.assertIsNone(premature,'second process wrote/returned while first was initializing')
        self.assert_locations(self.initial)

    def test_kill_between_read_and_first_write_releases_exclusive_access(self):
        one=self.execute(self.initial,'after_read',True)
        self.wait_for(lambda:(self.initial/'test-child-ready').is_file())
        self.assertFalse((self.initial/STORAGE).exists())
        one.kill()
        self.assertNotEqual(one.wait(timeout=5),0)
        self.assertEqual(self.execute(self.initial).wait(timeout=10),0)
        self.assert_locations(self.initial)

    def test_kill_after_moving_storage_to_nested_location_is_idempotent(self):
        self.assertEqual(self.execute(self.initial).wait(timeout=10),0)
        for path in (STORAGE,SETTINGS):
            f=self.initial/path
            data=json.loads(f.read_bytes())
            data['user_payload']={'note':'测试资料','value':[1,2,3]}
            f.write_bytes(json.dumps(data,ensure_ascii=False).encode('utf8'))
            f.with_suffix('.json.new').write_bytes(b'fixture user recovery')
        staging=self.base/'staging'
        self.initial.rename(staging)
        self.initial.mkdir()
        moved=self.initial/'新装'
        staging.rename(moved)
        child=self.execute(moved,'after_storage',True)
        self.wait_for(lambda:(moved/'test-child-ready').is_file())
        self.assertEqual(Path(json.loads((moved/SETTINGS).read_bytes())['portable_root']),self.initial)
        self.assertEqual(Path(json.loads((moved/STORAGE).read_bytes())['ai_output']),moved/'06_学习讲义')
        child.kill()
        self.assertNotEqual(child.wait(timeout=5),0)
        self.assertEqual(self.execute(moved).wait(timeout=10),0)
        settings,storage=self.assert_locations(moved)
        self.assertEqual(settings['user_payload'],storage['user_payload'])
        for path in (STORAGE,SETTINGS):
            self.assertEqual((moved/path).with_suffix('.json.new').read_bytes(),b'fixture user recovery')
        self.assertFalse((moved/'新装').exists())
        original=[(moved/path).read_bytes() for path in (CONFIG,STORAGE,SETTINGS)]
        self.assertEqual(self.execute(moved).wait(timeout=10),0)
        self.assertEqual([(moved/path).read_bytes() for path in (CONFIG,STORAGE,SETTINGS)],original)


    def test_later_user_selected_folder_is_not_bound_to_a_stale_anchor(self):
        self.assertEqual(self.execute(self.initial).wait(timeout=10),0)
        first=self.base/'迁移 B'
        self.initial.rename(first)
        self.assertEqual(self.execute(first).wait(timeout=10),0)
        second=self.base/'迁移 C'
        first.rename(second)
        storage=second/STORAGE
        d=json.loads(storage.read_bytes())
        d['ai_output']=str(self.base/'外部讲义')
        storage.write_bytes(json.dumps(d,ensure_ascii=False).encode('utf8'))
        self.assertEqual(self.execute(second).wait(timeout=10),0)
        self.assert_locations(second,self.base/'外部讲义')
        d['ai_output']=str(second/'自选讲义')
        storage.write_bytes(json.dumps(d,ensure_ascii=False).encode('utf8'))
        final=self.base/'迁移 D'
        second.rename(final)
        self.assertEqual(self.execute(final).wait(timeout=10),0)
        self.assert_locations(final,final/'自选讲义')

if __name__=='__main__':
    unittest.main(verbosity=2)
