"""Local acceptance: no downloaded model, no paid APIs, isolated profile + PATH."""
from pathlib import Path
import package_checks as checks
import hashlib,json,os,sys,subprocess,time,zipfile,shutil,tempfile,tomllib,re
start=time.perf_counter
base=Path(sys.argv[1]).resolve()
if len(sys.argv) > 2 and sys.argv[2:] not in (['--check-only'],['--inspect-only']):
    raise SystemExit("支持的选项：--inspect-only 或 --check-only")
try:
    checked = checks.inspect_zip(base)
except (ValueError, OSError, zipfile.BadZipFile) as exc:
    raise SystemExit("验包失败：" + str(exc))
print(f"验包通过：{checked} 个文件符合清单；来源、签名及分发许可仍需独立审核", flush=True)
if '--inspect-only' in sys.argv:
    raise SystemExit(0)
if not __debug__:
    raise SystemExit("执行冒烟测试时请移除 -O / PYTHONOPTIMIZE")
with tempfile.TemporaryDirectory(prefix='首次使用 ',dir=base.parent) as tmp:
    case=Path(tmp); root=case/'课程软件'
    with zipfile.ZipFile(base) as z:
        names=z.namelist()
        checks.check_names(z.infolist())
        t=start(); z.extractall(root)
        print('extraction', round(start()-t,3), 'files',len(names),'unpacked',sum(i.file_size for i in z.infolist()),flush=True)
    launcher=root/'启动课程学习助手.exe'
    for line in (root/'SHA256SUMS.txt').read_text(encoding='utf8').splitlines():
        sha, path = line.split('  ',1)
        with (root/path).open('rb') as stream:
            assert hashlib.file_digest(stream,'sha256').hexdigest()==sha, path
    print('manifest OK',flush=True)
    for name in ['home','temp','roam','local','cfg','cache','work']:
        (case/name).mkdir()
    system=Path(os.environ['SystemRoot'])
    env={k:v for k,v in os.environ.items() if k.upper() in ('SYSTEMROOT','WINDIR','COMSPEC','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE','PROGRAMDATA','SYSTEMDRIVE','OS','PROGRAMFILES','PROGRAMFILES(X86)','PATHEXT')}
    env.update(PATH=str(system/'System32')+';'+str(system),APPDATA=str(case/'roam'),USERPROFILE=str(case/'home'),LOCALAPPDATA=str(case/'local'),
               TEMP=str(case/'temp'),TMP=str(case/'temp'),HOME=str(case/'home'),XDG_CONFIG_HOME=str(case/'cfg'),XDG_CACHE_HOME=str(case/'cache'))
    assert not any(shutil.which(n,path=env['PATH']) for n in ['cargo','python','ffmpeg','node','yt-dlp','cl','git'])
    def run(args,timeout=24):
        proc=subprocess.run(list(map(str,args)),cwd=case/'work',env=env,capture_output=True,timeout=timeout,stdin=subprocess.DEVNULL,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
        if proc.returncode:
            raise RuntimeError((args[0],proc.returncode,proc.stdout.decode('utf8','replace')[-950:],proc.stderr.decode('utf8','replace')[-950:]))
        return proc
    partial=case/'partial'
    partial.mkdir()
    shutil.copyfile(launcher,partial/launcher.name)
    try:run([partial/launcher.name,'--initialize-only'])
    except RuntimeError:assert not (partial/'04_配置').exists()
    else:raise AssertionError('partial ZIP accepted')
    if '--check-only' not in sys.argv:
        # Launch the actual unsigned staging copy via its user entry point.
        # Only close the fresh process from this random extraction path.
        check=r'''$root=$args[0];$want=Join-Path $root '01_软件\当前版\course2md-desktop.exe';$sw=[Diagnostics.Stopwatch]::StartNew()
$entry=Start-Process -FilePath (Join-Path $root '启动课程学习助手.exe') -WorkingDirectory $root -PassThru
do {$gui=Get-Process -Name 'course2md-desktop' -ErrorAction SilentlyContinue|Where-Object {$_.Path -eq $want}|Select-Object -First 1; if($gui -and $gui.MainWindowHandle -ne 0){break}; Start-Sleep -Milliseconds 60}while($sw.Elapsed.TotalSeconds -lt 25)
if(!$gui -or $gui.MainWindowHandle -eq 0){throw 'No visible desktop window'}
$sw.Stop();Write-Output ("UI opened: "+$sw.Elapsed.TotalSeconds+" s; "+$gui.MainWindowTitle)
Start-Sleep -Milliseconds 1800; $gui.Refresh()
if($gui.HasExited -or !$gui.Responding){throw 'Window exited or unresponsive'}
if(!($gui.CloseMainWindow())){throw 'Close failed'}
if(!($gui.WaitForExit(12000))){throw 'App did not exit'}
'''
        # Use a fixed test harness, not the user's shell startup profile.
        code=check.replace('$root=$args[0]',"$root=$env:COURSE_TEST_DIR")
        env['COURSE_TEST_DIR']=str(root)
        res=run([system/'System32/WindowsPowerShell/v1.0/powershell.exe','-NoProfile','-NonInteractive','-Command',
            "$ErrorActionPreference='Stop';[Console]::OutputEncoding=[Text.Encoding]::UTF8;"+code],timeout=47)
        print(res.stdout.decode('utf8','replace').strip(),flush=True)
        pref=root/'04_配置/course2md/desktop-preferences'
        app=json.loads((pref/'application.json').read_bytes())['value']
        generation=json.loads((pref/'generation.json').read_bytes())['value']
        assert app['desktop']['setup_completed'] and generation['options']['transcript_source']=='subtitle',generation
        assert not generation['ai_proofread'] and not generation['ai_summary']
        print('desktop settings verified: setup complete, only subtitles, no AI',flush=True)
    run([launcher,'--initialize-only'])
    cfg=root/'04_配置/course2md/config.toml'
    settings=tomllib.loads(cfg.read_text(encoding='utf8'))
    assert settings['defaults']['transcript_source']=='subtitle' and settings['desktop']['setup_completed']
    assert Path(settings['defaults']['out'])==root/'05_课程资料'
    before=cfg.read_bytes()
    run([launcher,'--initialize-only'])
    assert before==cfg.read_bytes()
    # Test actual defaults after moving an initialized installation. Do not
    # override -o: an explicit output path would hide stale launcher defaults.
    old = root
    root = case/'移动后 课程软件'
    # Windows can hold a just-closed GUI executable briefly.
    deadline = time.monotonic() + 5
    while True:
        try:
            old.rename(root)
            break
        except PermissionError as exc:
            if exc.winerror not in (5, 32) or time.monotonic() >= deadline:
                raise
            time.sleep(.15)
    run([root/launcher.name,'--initialize-only'])
    cfg = root/'04_配置/course2md/config.toml'
    moved = tomllib.loads(cfg.read_text(encoding='utf8'))
    assert Path(moved['defaults']['out']) == root/'05_课程资料'
    media=root/'01_软件/course2md/runtime/media'
    env.update(PATH=str(media)+';'+str(root/'01_软件/course2md/runtime/llama')+';'+env['PATH'],XDG_CONFIG_HOME=str(root/'04_配置'),XDG_CACHE_HOME=str(root/'07_模型与缓存/cache'))
    feed=case/'小课.mp4'
    run([media/'ffmpeg.exe','-v','error','-nostdin','-f','lavfi','-i','color=c=green:s=640x360:r=12:d=6[a];color=c=purple:s=640x360:r=12:d=6[b];[a][b]concat=n=2:v=1:a=0','-f','lavfi','-i','sine=frequency=440:duration=12','-c:v','libx264','-preset','ultrafast','-pix_fmt','yuv420p','-c:a','aac', feed])
    feed.with_suffix('.srt').write_text('1\n00:00:00,000 --> 00:00:05,000\n字幕入口验证甲\n\n2\n00:00:05,000 --> 00:00:11,000\n课程输出验证乙\n',encoding='utf8')
    exe=root/'01_软件/当前版/course2md.exe'
    out=root/'05_课程资料'
    # No override of transcript source or use of a preexisting model.
    t=start(); res=run([exe,feed,'--formats','html,md','--no-llm','--no-summarize','--no-llm-hint'],timeout=50)
    print('native CLI to captions, seconds',round(start()-t,3),flush=True)
    print('output', [x.name for x in out.rglob('*') if x.is_file()][:28])
    htmls=[x.read_text(encoding='utf8') for x in out.rglob('*.html')]
    print('HTML checks',[(len(x), '字幕入口验证甲' in x, '课程输出验证乙' in x, '<img' in x) for x in htmls])
    print('transcript', next(out.rglob('transcript.json')).read_text(encoding='utf8')[:290])
    assert any('字幕入口验证甲' in text and '课程输出验证乙' in text and '<img' in text for text in htmls)
    z1=next(out.rglob('*学习包.zip'))
    with zipfile.ZipFile(z1) as bundle:
        assert bundle.testzip() is None and any(n.endswith('03_完整图文材料.md') for n in bundle.namelist())
    assert not old.exists() and next(out.rglob('transcript.json')).is_file()
    print('Moved installation: real default output confirmed, original folder not recreated')
    nocap=case/'silent.mp4'
    shutil.copyfile(feed,nocap)
    try: run([exe,nocap,'--formats','html','-o',case/'out2','--no-llm','--no-summarize','--no-llm-hint'],timeout=10)
    except RuntimeError as err:
        assert '字幕' in str(err) or 'subtitle' in str(err).lower(),str(err)
        print('No-caption input: clear failure, no implicit ASR')
    else: raise AssertionError('no-caption input did not fail')
    assert not list(case.rglob('*.gguf'))
    print('text, image, no model, fresh defaults and partial ZIP passed',flush=True)
