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
  const preview = query.get("edition").endsWith("-beta");
  const edition = query.get("edition").replace(/-beta$/, "");
  const language = query.get("lang");
  const style = document.createElement("style");
  style.textContent = edition === "lite" ? ".lite{max-width:"+query.get("width")+"px;max-height:"+query.get("height")+"px}" : "";
  document.head.appendChild(style);
  const lite = edition === "lite";
  const overlay = edition === "overlay";
  const source = {applicationId:"id", processId:42, displayName:"Test Player", processName:"test.exe", captureSupported:true};
  const settings = {
    language, theme:query.get("theme"), recognitionLanguage:"en", translationEnabled:true,
    subtitleDisplayMode:"bilingual", shortcuts:{startStop:"Ctrl+Shift+R",toggleOverlay:"Ctrl+Shift+O",showMain:"Ctrl+Shift+V",toggleFollow:"Ctrl+Shift+P"}, onboarding:{acceptedModelIds:["nemotron-streaming-en-0.6b-q8_0"]},
    audio:{applicationId:"id",applicationName:"Test Player",mode:"application"},
    subtitle:{displayMode:"captions",fontSize:18,fontColor:"#ffffff",lineHeight:1.3,
      fontFamily:"Segoe UI",padding:8,maxLines:4,showPrevious:true,followLatest:true,
      backgroundOpacity:0.7,windowOpacity:1,backgroundColor:"#101010",hideAfterSeconds:2},
  };
  const status={state:"capturing",sessionId:"1",updatedAtMs:1,startedAtMs:1,application:source};
  const model={id:"nemotron-streaming-en-0.6b-q8_0",name:"English",license:"NVIDIA Open Model License",installed:true,inferenceSupported:true};
  const values={
    list_microphones:[
      {powerEpoch:0,name:"Default input",id:"one",isDefault:true,available:true},
      {powerEpoch:0,name:"USB mic",id:"two",isDefault:false,available:true},
      {powerEpoch:0,name:"Disconnected",id:"off",isDefault:false,available:false}
    ],
    save_settings:settings,
    "plugin:app|identifier":(lite?"com.voxen.lite":"com.voxen.desktop")+(preview?".beta":""),
    get_settings:settings, get_capture_status:{status,metrics:null}, list_capture_sources:{sources:[source]},
    get_asr_status:{state:"ready"}, get_overlay_state:{visible:true}, get_environment:{gpus:[]},
    get_app_info:{name:(lite?"Voxen Lite":"Voxen")+(preview?" Beta":""),version:preview?"0.5.0-beta.2":"0.4.1"},get_storage_info:{}, get_backend_status:{},
    get_translation_status:{available:true,missingModels:[],corruptModels:[],recognitionLanguage:"en"},
    list_sessions:[],list_models:{models:[model]},get_shortcut_status:{shortcuts:[]}
  };
  const setup = query.get("setup");
  if (setup) {
    values.get_capture_status.status={...status,state:"idle",finishedAtMs:2,updatedAtMs:2};
    if (setup === "source") values.list_capture_sources.sources=[];
    if (setup === "license") settings.onboarding.acceptedModelIds=[];
  }
  let denyMic=false;
  const calls=[];
  window.isTauri=true;
  mockWindows(overlay?"overlay":"main");
  mockIPC((cmd,args)=>{ calls.push([cmd,args]); if(denyMic && cmd==="start_microphone") throw {code:"mic_denied",message:"access denied"}; return values[cmd] ?? null; },{shouldMockEvents:true});
  const check=(ok,msg)=>{if(!ok)throw Error(msg)};
  const send=(event,payload)=>window.__TAURI_INTERNALS__.invoke("plugin:event|emit",{event,payload});
  const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const find=s=>document.querySelector(s);
  window.addEventListener("error",e=>document.title="FAIL "+e.message);
  (async()=>{
    const selector=overlay?".overlay-captions":lite?".lite-start":".live-primary-action";
    for(let i=0;i<80&&!find(selector);i++)await wait(50);
    check(find(selector),"missing "+selector+" "+document.title+" "+document.body.innerText.slice(0,100));
    const checkLiteLayout = () => {
      const list=find(".lite-scroll"), root=find(".lite").getBoundingClientRect();
      const start=find(".lite-start").getBoundingClientRect(), overlayButton=find(".lite-overlay").getBoundingClientRect();
      const tools=find(".lite-tools").getBoundingClientRect();
      check(list.getBoundingClientRect().bottom<=tools.top && tools.bottom<=start.top,"Lite tools clipped");
      check(list.scrollWidth<=list.clientWidth+1,"Lite content overflows");
      check(list.getBoundingClientRect().bottom<=start.top && start.bottom<=overlayButton.top && overlayButton.bottom<=root.bottom,"Lite actions overlap or clipped");
    };
    if(lite) {
      checkLiteLayout();
      if (setup) {
        check(find(selector).textContent.includes("Start transcription"),"missing permanent start");
        check(find(selector).disabled && find("#lite-start-hint"),"missing setup guidance");
        if(setup==="license") check(find(".lite-model-link"),"missing model shortcut");
        document.title="PASS";
        return;
      }
      check(/Stop transcription|停止转录/.test(find(selector).textContent),"missing stop");
    } else if (!overlay) {
      const card=find(".live-translation-controls");
      const bounds=card.getBoundingClientRect();
      for(const control of card.querySelectorAll(".toggle,.segmented__item")){
        const rect=control.getBoundingClientRect();
        check(rect.right<=bounds.right-9 && rect.left>=bounds.left+9 && control.scrollWidth<=control.clientWidth+1,"translation overflow");
      }
      check(card.querySelectorAll(".segmented__item").length===3,"missing translation modes");
    }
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
        checkLiteLayout();
        check(find(".lite").scrollWidth<=find(".lite").clientWidth+1,"horizontal overflow");
        await send("capture-status",{...status,state:"starting",sessionId:"2",startedAtMs:3,updatedAtMs:3});
        await send("capture-status",{...status,state:"idle",finishedAtMs:4,updatedAtMs:4});
        await wait(100);
        check(!calls.some(([cmd])=>cmd==="hide_overlay"),"stale stop");
        await send("capture-status",{...status,state:"idle",sessionId:"2",startedAtMs:3,finishedAtMs:5,updatedAtMs:5});
        await wait(100);
        check(calls.some(([cmd])=>cmd==="hide_overlay"),"current stop");
        check(/Start transcription|开始转录/.test(find(selector).textContent) && !find(selector).disabled,"missing start");
        if (!preview) {
          values.start_capture={status:{...status,sessionId:"app",startedAtMs:6,updatedAtMs:6},metrics:null};
          find(selector).click();await wait(100);
          check(calls.some(([cmd,a])=>cmd==="start_capture" && a.applicationId==="id"),"application start failed");
        }
      }
    }
    if (!overlay) {
      check(!!find(".mic-controls")===preview,"wrong microphone gate");
      check(!calls.some(([cmd])=>cmd==="list_microphones"||cmd==="start_microphone"),"automatic mic access");
    }
    if (preview && !overlay) {
      const idle={...status,state:"idle",sessionId:"3",startedAtMs:8,finishedAtMs:9,updatedAtMs:9};
      await send("capture-status",idle);
      await wait(150);
      const change=(el,value)=>{el.value=value;el.dispatchEvent(new Event("change",{bubbles:true}))};
      change(find(".mic-row select"),"mic");
      await wait(150);
      if(lite) checkLiteLayout();
      const input=find(".mic-controls > select");
      check(input?.value==="one" && input.querySelector('[value="off"]').disabled,"default or unavailable input");
      check(find(selector).disabled,"missing consent guard");
      const rescan=async()=>{window.dispatchEvent(new Event("focus"));await wait(100)};
      find(".mic-controls input").click(); await wait(80);
      values.list_microphones=values.list_microphones.map(m=>({...m,isDefault:m.id==="two"}));
      await rescan();
      check(input.value==="one" && find(".mic-controls input").checked,"changed default replaced explicit selection");
      values.list_microphones=values.list_microphones.map(m=>m.id==="one"?{...m,available:false}:m);
      await rescan();
      check(!input.value && !find(".mic-controls input").checked && find(selector).disabled,"idle unplug kept authorization");
      values.list_microphones=values.list_microphones.map(m=>m.id==="off"?m:{...m,available:true,isDefault:m.id==="one"});
      await rescan();
      check(input.value==="one" && !find(".mic-controls input").checked && find(selector).disabled,"idle reconnect restored consent");
      find(".mic-controls input").click();await wait(80);
      values.list_microphones=values.list_microphones.map(m=>({...m,powerEpoch:2}));
      await rescan();
      check(input.value==="one" && !find(".mic-controls input").checked && find(selector).disabled,"wake retained microphone consent");
      check(!calls.some(([cmd])=>cmd==="start_microphone"),"automatic microphone restart after wake");
      change(input,"two"); await wait(80);
      find(".mic-controls input").click();await wait(80);
      find(".mic-controls > button").click();await wait(100);
      check(calls.some(([cmd,a])=>cmd==="start_microphone" && a.deviceId==="two" && a.powerEpoch===2 && a.testOnly && a.confirmed),"test did not use selected device");
      const mic={...status,application:null,microphone:values.list_microphones[1],scope:"microphone_test",sessionId:null,streamId:"test",startedAtMs:10,updatedAtMs:10};
      await send("capture-status",mic);await wait(120);
      const sample={sessionId:null,streamId:"test",updatedAtMs:10,peakLevel:0.5};
      await send("capture-metrics",sample);await wait(60);
      const level=find(".input-meter meter")?.value;
      check(level>0,"missing microphone test level");
      await send("capture-metrics",{...sample,streamId:"obsolete",updatedAtMs:11,peakLevel:0});await wait(60);
      check(find(".input-meter meter")?.value===level,"stale microphone test level");
      check(find(".mic-row select").disabled && document.body.innerText.includes("USB mic"),"mic not locked");
      const stops=calls.filter(([cmd])=>cmd==="stop_capture").length;
      find(selector).click();await wait(100);
      check(calls.filter(([cmd])=>cmd==="stop_capture").length===stops+1,"test not stopped");
      await send("capture-status",{...mic,state:"idle",finishedAtMs:11,updatedAtMs:11});await wait(120);
      values.start_microphone={status:{...mic,scope:"microphone",sessionId:"live",startedAtMs:12,updatedAtMs:12},metrics:null};
      find(selector).click();await wait(100);
      check(calls.some(([cmd,a])=>cmd==="start_microphone" && a.deviceId==="two" && a.powerEpoch===2 && !a.testOnly && a.confirmed),"mic transcription start "+document.body.innerText.slice(0,150));
      await send("capture-status",{...values.start_microphone.status,state:"error",finishedAtMs:14,updatedAtMs:14,lastError:{code:"mic_unavailable",atMs:14}});
      await wait(150);
      check(!find(".mic-controls input")?.checked && !calls.some(([cmd])=>cmd==="start_capture"),"fallback after microphone loss");
      values.list_microphones = [values.list_microphones[0]];
      find(".mic-row button").click();
      await wait(100);
      check(find(".mic-controls > select").value==="" && find(selector).disabled,"default silently replaced disconnected input");
      values.list_microphones.push(mic.microphone);
      find(".mic-row button").click();
      await wait(100);
      check(find(".mic-controls > select").value==="two" && !find(".mic-controls input").checked && find(selector).disabled,"reconnect bypassed consent");
      check(calls.filter(([cmd])=>cmd==="start_microphone").length===2,"automatic microphone restart");
      denyMic=true;
      for(const button of [".mic-controls > button",selector]){
        find(".mic-controls input").click();await wait(80);
        check(!find(button).disabled,"unable to retry microphone");
        find(button).click();await wait(120);
        check(!find(".mic-controls input")?.checked && find(selector).disabled,"failed start kept consent");
      }
      check(calls.filter(([cmd])=>cmd==="start_microphone").length===4,"unexpected mic retry");
      change(find(".mic-row select"),"application");await wait(100);
      const scans=calls.filter(([cmd])=>cmd==="list_microphones").length;
      await rescan();
      check(!find(".mic-controls input") && calls.filter(([cmd])=>cmd==="list_microphones").length===scans,"mic polling after switching to application");
      check(!calls.some(([cmd])=>cmd==="start_capture"),"automatic application capture after mic failure");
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
  for(const [edition,lang,theme,width,height,scale,setup=""] of [
    ["lite-beta","en-US","dark",400,490,1,"source"],["lite-beta","en-US","dark",350,410,1,"license"],
    ["lite","zh-CN","light",350,410,1],["lite","en-US","dark",400,480,1.25],
    ["standard","zh-CN","dark",1024,680,1.5],["standard","en-US","light",1280,820,2],
    ["lite-beta","en-US","dark",400,490,1],["lite-beta","zh-CN","dark",350,410,1],["standard-beta","en-US","light",1024,680,1],
    ["overlay","zh-CN","dark",460,140,1]
  ]){
    const url="http://127.0.0.1:"+server.address().port+"/"+(edition==="overlay"?"overlay":"index")+".html?"+new URLSearchParams({edition,lang,theme,width,height,setup});
    const {stdout,stderr}=await promisify(execFile)(process.env.CHROMIUM_PATH || "C:/Program Files/Google/Chrome/Application/chrome.exe",
      ["--headless","--disable-gpu","--no-first-run","--user-data-dir="+profile,"--window-size="+width+","+height,
       "--force-device-scale-factor="+scale,"--virtual-time-budget=7000","--dump-dom",url],{windowsHide:true,timeout:30000});
    if (!stdout) console.log(stderr.slice(0,200));
    const result=stdout.match(/<title>(.*?)<\/title>/s)?.[1];
    console.log(edition,lang,theme,scale,setup,result);
    if(result!=="PASS")process.exitCode=1;
  }
} finally {
  server.close();
  if (!profile.startsWith(join(tmpdir(),"voxen-ui-"))) throw Error("Unexpected profile directory");
  await new Promise(resolve=>setTimeout(resolve,1500));
  rmSync(profile,{recursive:true,force:true,maxRetries:5});
}
