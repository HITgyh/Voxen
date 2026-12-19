// After npm run build, run node scripts/ui-smoke.mjs on Windows.
// Only the compiled UI and a synthetic IPC transport run in the browser.
import { createServer } from "node:http";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { readFileSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

function exercise() {
  const query = new URLSearchParams(location.search);
  const edition = query.get("edition");
  const language = query.get("lang");
  const style = document.createElement("style");
  style.textContent = edition === "lite" ? ".lite{max-width:"+query.get("width")+"px;max-height:"+query.get("height")+"px}" : "";
  document.head.appendChild(style);
  const lite = edition === "lite";
  const overlay = edition === "overlay";
  const source = {applicationId:"id", processId:42, displayName:"Test Player", processName:"test.exe", captureSupported:true};
  const settings = {
    language, theme:query.get("theme"), recognitionLanguage:"en", translationEnabled:true,
    subtitleDisplayMode:"bilingual", shortcuts:{startStop:"Ctrl+Shift+R",toggleOverlay:"Ctrl+Shift+O",showMain:"Ctrl+Shift+V",toggleFollow:"Ctrl+Shift+P"}, onboarding:{acceptedModelIds:[]},
    audio:{applicationId:"id",applicationName:"Test Player",mode:"application"},
    subtitle:{displayMode:"captions",fontSize:18,fontColor:"#ffffff",lineHeight:1.3,
      fontFamily:"Segoe UI",padding:8,maxLines:4,showPrevious:true,followLatest:true,
      backgroundOpacity:0.7,windowOpacity:1,backgroundColor:"#101010",hideAfterSeconds:2},
  };
  const status={state:"capturing",sessionId:"1",updatedAtMs:1,startedAtMs:1,application:source};
  const model={id:"nemotron-streaming-en-0.6b-q8_0",name:"English",license:"test",installed:true,inferenceSupported:true};
  const values={
    save_settings:settings,
    "plugin:app|identifier":lite?"com.voxen.lite":"com.voxen.desktop",
    get_settings:settings, get_capture_status:{status,metrics:null}, list_capture_sources:{sources:[source]},
    get_asr_status:{state:"ready"}, get_overlay_state:{visible:true}, get_environment:{gpus:[]},
    get_app_info:{version:"0.4.1"},get_storage_info:{}, get_backend_status:{},
    get_translation_status:{available:true,missingModels:[],corruptModels:[],recognitionLanguage:"en"},
    list_sessions:[],list_models:{models:[model]},get_shortcut_status:{shortcuts:[]}
  };
  const calls=[];
  window.isTauri=true;
  mockWindows(overlay?"overlay":"main");
  mockIPC((cmd,args)=>{ calls.push([cmd,args]); return values[cmd] ?? null; },{shouldMockEvents:true});
  const check=(ok,msg)=>{if(!ok)throw Error(msg)};
  const send=(event,payload)=>window.__TAURI_INTERNALS__.invoke("plugin:event|emit",{event,payload});
  const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const find=s=>document.querySelector(s);
  window.addEventListener("error",e=>document.title="FAIL "+e.message);
  (async()=>{
    const selector=overlay?".overlay-captions":lite?".lite-start":".live-primary-action";
    for(let i=0;i<80&&!find(selector);i++)await wait(50);
    check(find(selector),"missing "+selector+" "+document.title+" "+document.body.innerText.slice(0,100));
    if (overlay) {
      const segment={seq:1,segmentId:"a",sessionId:"1",text:"This is a long sentence. ".repeat(15),revision:1,isFinal:true};
      await send("transcript-event",segment);
      await wait(250);
      check(find(".overlay-line"),"missing caption");
      await send("translation-event",{sessionId:"1",segmentId:"a",status:"completed",isFinal:true,translatedText:"很长的一句双语字幕".repeat(12)});
      await wait(250);
      const rows=[...document.querySelectorAll(".overlay-line")].map(line=>line.getBoundingClientRect());
      check(rows.length===2 && rows[0].bottom<=rows[1].top+1,"bilingual rows overlap or missing");
      await wait(2250);
      check(calls.some(([cmd,a])=>cmd==="set_overlay_silent"&&a.silent),"timeout");
      await send("transcript-event",{...segment,seq:2,segmentId:"b"});
      await wait(150);
      check(calls.some(([cmd,a])=>cmd==="set_overlay_silent"&&!a.silent),"resume");
    } else {
      await send("capture-status",{...status,state:"reconnecting",updatedAtMs:2});
      await wait(160);
      check(!find(selector).disabled,"cannot stop on reconnect");
      find(selector).click();
      await wait(150);
      check(calls.some(([cmd])=>cmd==="stop_capture"),"no stop request");
      if(lite){
        find("button[aria-expanded]").click();
        await wait(150);
        check(find(".silence-delay select"),"missing delay "+document.title+" "+document.body.innerText.slice(-200));
        check(!document.body.innerText.includes("{count}"),"untranslated duration");
        const presets=find(".silence-delay select");
        presets.value="movie";
        presets.dispatchEvent(new Event("change",{bubbles:true}));
        // Keep virtual time from advancing past the browser's real lock handoff.
        let saved=false;
        void navigator.locks.request("voxen.settings", () => { saved=true; });
        for(let n=0;!saved && n<30;n++) await fetch("/mock.js",{cache:"no-store"});
        await wait(100);
        check(calls.some(([cmd,args])=>cmd==="save_settings"&&args.settings.subtitle.fontSize===24),"preset not saved "+calls.slice(-6).map(([cmd])=>cmd)+" "+document.body.innerText.slice(0,280));
        check(find(".lite").scrollWidth<=find(".lite").clientWidth+1,"horizontal overflow");
        await send("capture-status",{...status,state:"starting",sessionId:"2",startedAtMs:3,updatedAtMs:3});
        await send("capture-status",{...status,state:"idle",finishedAtMs:4,updatedAtMs:4});
        await wait(100);
        check(!calls.some(([cmd])=>cmd==="hide_overlay"),"stale stop");
        await send("capture-status",{...status,state:"idle",sessionId:"2",startedAtMs:3,finishedAtMs:5,updatedAtMs:5});
        await wait(100);
        check(calls.some(([cmd])=>cmd==="hide_overlay"),"current stop");
      }
    }
    document.title="PASS";
  })().catch(e=>document.title="FAIL "+e.message);
}

const server=createServer((request,response)=>{
  const path=new URL(request.url,"http://localhost").pathname;
  if(path==="/mock.js"){
    response.setHeader("Content-Type","text/javascript");
    return response.end(readFileSync("node_modules/@tauri-apps/api/mocks.js","utf8")+"\n("+exercise.toString()+")()");
  }
  if(path==="/index.html"||path==="/overlay.html"){
    response.setHeader("Content-Type","text/html; charset=utf-8");
    return response.end(readFileSync("dist"+path,"utf8").replace('<script type="module"', '<script type="module" src="/mock.js"></script><script type="module"'));
  }
  if(/^\/assets\/[\w-]+\.(css|js)$/.test(path)){
    response.setHeader("Content-Type",path.endsWith(".js")?"text/javascript":"text/css");
    return response.end(readFileSync("dist"+path));
  }
  response.writeHead(404).end();
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
const profile=mkdtempSync(join(tmpdir(),"voxen-ui-"));
try {
  for(const [edition,lang,theme,width,height,scale] of [
    ["lite","zh-CN","light",350,410,1],["lite","en-US","dark",400,480,1.25],
    ["standard","zh-CN","dark",1024,680,1.5],["standard","en-US","light",1280,820,2],
    ["overlay","zh-CN","dark",460,140,1]
  ]){
    const url="http://127.0.0.1:"+server.address().port+"/"+(edition==="overlay"?"overlay":"index")+".html?"+new URLSearchParams({edition,lang,theme,width,height});
    const {stdout,stderr}=await promisify(execFile)(process.env.CHROMIUM_PATH || "C:/Program Files/Google/Chrome/Application/chrome.exe",
      ["--headless","--disable-gpu","--no-first-run","--user-data-dir="+profile,"--window-size="+width+","+height,
       "--force-device-scale-factor="+scale,"--virtual-time-budget=7000","--dump-dom",url],{windowsHide:true,timeout:30000});
    if (!stdout) console.log(stderr.slice(0,200));
    const result=stdout.match(/<title>(.*?)<\/title>/s)?.[1];
    console.log(edition,lang,theme,scale,result);
    if(result!=="PASS")process.exitCode=1;
  }
} finally {
  server.close();
  if (!profile.startsWith(join(tmpdir(),"voxen-ui-"))) throw Error("Unexpected profile directory");
  await new Promise(resolve=>setTimeout(resolve,1500));
  rmSync(profile,{recursive:true,force:true,maxRetries:5});
}
