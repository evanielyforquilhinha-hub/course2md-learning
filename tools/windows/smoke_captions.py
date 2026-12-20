"""Offline fixture for a blank, disposable browser profile. Does not open user tabs."""
from pathlib import Path
from tempfile import TemporaryDirectory
import base64,subprocess,os,sys,re
page=Path(sys.argv[1]).resolve()
base=Path(sys.argv[2]).resolve()
with TemporaryDirectory(dir=base,prefix="轻量验收 ") as td:
    td=Path(td); video=td/'demo.mp4'
    subprocess.run([sys.argv[3],'-v','error','-nostdin','-f','lavfi','-i','color=c=yellow:size=320x180:r=3:d=20[a];color=c=blue:size=320x180:r=3:d=20[b];[a][b]concat=n=2:v=1:a=0','-c:v','libx264','-pix_fmt','yuv420p',video],check=True)
    data=base64.b64encode(video.read_bytes()).decode()
    test=r"""
<script>
(async()=>{
  let mediaEvents=[];for(let e of ['loadstart','loadedmetadata','loadeddata','error','seeked','progress','canplay','abort'])video.addEventListener(e, () => mediaEvents.push([e,video.error?.code,Date.now(),video.duration].join(':')));
  const check=(x,label)=>{if(!x)throw Error(label)};
  // Yield frequently so virtual time cannot leap ahead of asynchronous video decoding.
  const pump=setInterval(()=>{let a=document.createElement('canvas');a.width=8;a.height=8;a.getContext('2d').fillRect(0,0,4,4);a.toDataURL()}, 3);
  const report=document.createElement('output');document.body.append(report);
  try{
    check(parseCaptions('WEBVTT\n\n00:01.000 --> 00:02.000 align:start\n<b>ok</b>')[0].words==='ok','vtt');
    check(parseCaptions('1\r\n00:00:00,050 --> 00:00:02,000\r\nok\r\n')[0].t===.05,'srt');
    check(group([{t:0},{t:29},{t:30}],30).length===2,'groups');
    check(clock(3601)==='01:00:01','clock');
    check(await readCaptions(new Blob([Uint8Array.of(255,254,45,78)]))==='中','utf16le');
    check(await readCaptions(new Blob([Uint8Array.of(254,255,78,45)]))==='中','utf16be');
    await make();check($('state').classList.contains('bad'),'empty');
    await make(true);check(!($('save').hidden)&&$('result').querySelectorAll('img').length===2,'example');
    $('clear').click();check($('save').hidden,'clear');
    const pick=(id,file)=>{let dt=new DataTransfer;dt.items.add(file);$(id).files=dt.files;labels()};
    pick('caption',new File(['1\n00:00:00,000 --> 00:00:01,000\n<img src=x onerror=oops>\n\n2\n00:00:32,000 --> 00:00:36,000\n第二句'], '课.srt'));
    await make();
    check($('result').querySelectorAll('img').length===0 && $('result').textContent.includes('<img src=')&&!$('save').hidden,'escaped');
    pick('movie',new File([Uint8Array.from(atob('DEMO_DATA'),v=>v.charCodeAt(0))],'课.mp4',{type:'video/mp4'}));
    await make();
    check($('result').querySelectorAll('img').length===2 && $('result').querySelectorAll('img')[0].src!==$('result').querySelectorAll('img')[1].src&&!$('save').hidden&&$('result').querySelector('img')?.src.startsWith('data:image/jpeg')&&$('result').textContent.includes('第二句'),'file entry: '+$('state').innerText);
    report.textContent='PASS: '+$('state').innerText;
  }catch(e){report.textContent='FAIL: '+e.message+' '+JSON.stringify(mediaEvents)}finally{clearInterval(pump)}
})()
</script>
"""
    instrument=td/'test.html'
    instrument.write_text(page.read_text(encoding='utf8').removesuffix('</html>')+test.replace('DEMO_DATA',data)+'</html>',encoding='utf8')
    chrome=Path(os.environ['ProgramFiles'])/'Google/Chrome/Application/chrome.exe'
    proc=subprocess.run([str(chrome),'--headless=new','--disable-background-networking','--no-first-run','--disable-sync','--no-default-browser-check','--disable-extensions','--disable-component-update','--user-data-dir='+str(td/'emptyprofile'),'--autoplay-policy=no-user-gesture-required','--virtual-time-budget=16000','--dump-dom',instrument.as_uri()],capture_output=True,encoding='utf8',errors='replace',timeout=40,creationflags=subprocess.CREATE_NO_WINDOW)
    result=re.findall('<output>(.*?)</output>',proc.stdout)
    print('browser',proc.returncode,'checks',result,'page bytes',page.stat().st_size,flush=True)
    if not result or not result[-1].startswith('PASS'):
        print(re.findall('<div id="state"[^>]*>(.*?)</div>',proc.stdout))
        print(proc.stderr[-300:])
        raise SystemExit(1)
