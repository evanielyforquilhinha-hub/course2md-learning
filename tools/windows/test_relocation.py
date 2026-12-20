"""Run on Windows; compile only the bootstrapper and use temporary media file markers."""
import json, os, shutil, subprocess, tempfile, tomllib, unittest
from pathlib import Path

@unittest.skipUnless(os.name == 'nt', 'Windows .NET Framework required')
class RelocationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory(prefix='move-')
        cls.addClassCleanup(cls.temp.cleanup)
        cls.bin = Path(cls.temp.name)/'check.exe'
        compiler = Path(os.environ['SystemRoot'])/'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
        subprocess.run([str(compiler),'/nologo','/target:winexe','/platform:x64','/optimize+',
            '/codepage:65001','/r:System.Web.Extensions.dll','/r:System.Windows.Forms.dll',
            '/out:'+str(cls.bin),str(Path(__file__).with_name('PortableLauncher.cs'))],
            check=True, timeout=20, cwd=cls.temp.name, creationflags=subprocess.CREATE_NO_WINDOW)

    def setUp(self):
        part = tempfile.TemporaryDirectory(prefix='test-',dir=self.temp.name)
        self.addCleanup(part.cleanup)
        self.old = Path(part.name)/"首次 课程'A"
        self.new = Path(part.name)/"移动后 B"
        self.old.mkdir()
        for file in ('01_软件/当前版/course2md-desktop.exe','01_软件/当前版/course2md.exe',
                     '01_软件/course2md/runtime/media/ffmpeg.exe','01_软件/course2md/runtime/media/ffprobe.exe',
                     '03_工具/学习讲义生成器/study.py','03_工具/runtime/python/python.exe'):
            item = self.old/file
            item.parent.mkdir(exist_ok=True,parents=True)
            item.touch()
        shutil.copyfile(self.bin,self.old/'launch.exe')
        self.cfg = Path('04_配置/course2md/config.toml')
        self.initialize(self.old)

    def initialize(self,root):
        subprocess.run([str(root/'launch.exe'),'--initialize-only'],cwd=root,
                       creationflags=subprocess.CREATE_NO_WINDOW,timeout=10,check=True)

    def move(self):
        self.old.rename(self.new)
        self.initialize(self.new)
        self.assertFalse(self.old.exists())

    def expect_root(self,root):
        config = tomllib.loads((root/self.cfg).read_text(encoding='utf8'))
        self.assertEqual(Path(config['defaults']['out']),root/'05_课程资料')
        self.assertEqual(config['defaults']['transcript_source'],'subtitle')
        self.assertIs(config['desktop']['setup_completed'],True)
        settings=json.loads((root/'03_工具/学习讲义生成器/settings.json').read_bytes())
        self.assertEqual(Path(settings['course_root']),root/'05_课程资料')
        self.assertEqual(Path(settings['outputs_root']),root/'06_学习讲义')
        self.assertEqual(Path(settings['config_path']),root/self.cfg)

    def test_untouched_defaults_follow_move_and_back(self):
        self.expect_root(self.old)
        self.move()
        self.expect_root(self.new)
        self.new.rename(self.old)
        self.initialize(self.old)
        self.expect_root(self.old)

    def test_explicit_output_is_retained(self):
        external = self.old.parent/'单独存放'
        value = ('[defaults]\nout = '+json.dumps(str(external),ensure_ascii=False)+'\n').encode()
        (self.old/self.cfg).write_bytes(value)
        self.move()
        self.assertEqual((self.new/self.cfg).read_bytes(),value)

    def test_edited_settings_are_not_rewritten(self):
        for_edit = self.old/self.cfg
        edited = for_edit.read_bytes()+b'# user-edited\n'
        for_edit.write_bytes(edited)
        self.move()
        self.assertEqual((self.new/self.cfg).read_bytes(),edited)

    def test_preserve_workspace_and_existing_sidecar(self):
        workspace = self.cfg.parent/'desktop-workspace.json'
        (self.old/workspace).write_bytes(b'{"meta":"owner"}')
        sidecar = self.cfg.with_suffix('.toml.new')
        (self.old/sidecar).write_bytes(b'owner sidecar')
        self.move()
        self.assertEqual((self.new/workspace).read_bytes(),b'{"meta":"owner"}')
        self.assertEqual((self.new/sidecar).read_bytes(),b'owner sidecar')
        self.expect_root(self.new)

    def test_second_initialize_does_not_touch_config(self):
        cfg=self.old/self.cfg
        before=(cfg.read_bytes(),cfg.stat().st_mtime_ns)
        self.initialize(self.old)
        self.assertEqual((cfg.read_bytes(),cfg.stat().st_mtime_ns),before)

    managed = (Path('04_配置/storage.json'),Path('03_工具/学习讲义生成器/settings.json'))

    def test_preserve_storage_recovery_file_on_move(self):
        name=self.managed[0].with_suffix('.json.new')
        data='{"ai_output":"课程暂存"}'.encode('utf8')
        (self.old/name).write_bytes(data)
        self.move()
        self.assertTrue((self.new/name).is_file(), 'storage.json.new removed')
        self.assertEqual((self.new/name).read_bytes(),data)
        self.expect_root(self.new)

    def test_preserve_settings_recovery_file_on_move(self):
        name=self.managed[1].with_suffix('.json.new')
        data='{"model":"独立副本"}'.encode('utf8')
        (self.old/name).write_bytes(data)
        self.move()
        self.assertTrue((self.new/name).is_file(), 'settings.json.new removed')
        self.assertEqual((self.new/name).read_bytes(),data)
        self.expect_root(self.new)

    def test_existing_new_directories_never_block_first_start(self):
        for path in self.managed:
            (self.old/path).unlink()
            (self.old/path.with_suffix('.json.new')).mkdir()
        self.initialize(self.old)
        self.expect_root(self.old)
        for path in self.managed:
            self.assertTrue((self.old/path.with_suffix('.json.new')).is_dir())

    def test_current_json_not_reformatted_or_replaced(self):
        expected={}
        for name in self.managed:
            path=self.old/name
            values=json.loads(path.read_bytes())
            values['user_data']={'labels':['课程A','内容B'],'example':True}
            path.write_text(json.dumps(values,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
            os.utime(path,(1700000000,1700000000))
            expected[path]=(path.read_bytes(),path.stat().st_mtime_ns)
        self.initialize(self.old)
        for path,snapshot in expected.items():
            with self.subTest(name=path.name):
                self.assertEqual((path.read_bytes(),path.stat().st_mtime_ns),snapshot)

    def test_external_handout_folder_and_user_keys_survive_move(self):
        external=self.old.parent/'另存讲义'
        for name in self.managed:
            path=self.old/name
            values=json.loads(path.read_bytes())
            values['user_data']={'flags':[True,False,3],'title':'名字'}
            if name==self.managed[0]:
                values['ai_output']=str(external)
            path.write_text(json.dumps(values,ensure_ascii=False,indent=2),encoding='utf8')
        frozen=(self.old/self.managed[0]).read_bytes()
        self.move()
        self.assertEqual((self.new/self.managed[0]).read_bytes(),frozen)
        settings=json.loads((self.new/self.managed[1]).read_bytes())
        self.assertEqual(settings['user_data'],{'flags':[True,False,3],'title':'名字'})
        self.assertEqual(Path(settings['outputs_root']),external)
        self.assertEqual(Path(settings['portable_root']),self.new)
        self.assertFalse(list(self.new.rglob('*.tmp')))
        self.assertFalse(external.exists())

    def test_malformed_settings_must_not_rewrite_any_existing_files(self):
        (self.old/self.managed[1]).write_bytes(b'{"model":')
        expected={path:path.read_bytes() for path in self.old.rglob('*') if path.is_file()}
        with self.assertRaises(subprocess.CalledProcessError):
            self.initialize(self.old)
        self.assertEqual({p:p.read_bytes() for p in self.old.rglob('*') if p.is_file()},expected)

    def test_bad_storage_rejects_move_before_updating_defaults(self):
        (self.old/self.managed[0]).write_bytes(b'{"ai_output":')
        self.old.rename(self.new)
        expected={path:path.read_bytes() for path in self.new.rglob('*') if path.is_file()}
        with self.assertRaises(subprocess.CalledProcessError):
            self.initialize(self.new)
        self.assertEqual({p:p.read_bytes() for p in self.new.rglob('*') if p.is_file()},expected)

    def test_deep_but_supported_installation_path(self):
        # All managed paths fit into the usual pre-long-path Windows limits.
        # Reserving a staging file must not add 37 chars to the longest config name.
        room=203-len(str(self.old.parent))-1
        if room < 4:
            self.skipTest('use a shorter TEMP path for this fixture')
        deep=self.old.parent/('新位置'+'x'*(room-3))
        self.old.rename(deep)
        self.initialize(deep)
        self.expect_root(deep)
        self.assertFalse(self.old.exists())

if __name__=='__main__':
    unittest.main(verbosity=2)
