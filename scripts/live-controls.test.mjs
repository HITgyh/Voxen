import assert from "node:assert/strict";
import test from "node:test";
import { acceptStatus, isActive, meterValue, orderRecent, rebaseDraft, remember } from "../src/services/liveControls.ts";
import { captionLayout } from "../src/services/subtitleStyle.ts";

test("old snapshots and delayed stops cannot replace a newer session", () => {
  const now = {sessionId:"current", startedAtMs:100, updatedAtMs:125};
  const stop = {...now, updatedAtMs:140, finishedAtMs:140};
  assert.equal(acceptStatus(now, {...now, updatedAtMs:120}), false);
  assert.equal(acceptStatus(now, stop), true);
  assert.equal(acceptStatus(stop, {...now, updatedAtMs:150}), false);
  assert.equal(acceptStatus({...now,sessionId:"next",startedAtMs:150},stop),false);
  assert.equal(acceptStatus(now, {sessionId:null}),false);
});
test("device recovery and loading retain the stop action", () => {
  for (const state of ["starting","capturing","device_changed","reconnecting","resuming","reconnected"]) assert.ok(isActive(state));
  for (const state of ["idle","target_process_exited","error","reconnect_failed"]) assert.ok(!isActive(state));
});
test("input meter distinguishes silence, signal, speech and queued ASR", () => {
  assert.deepEqual(meterValue(null), {label:"quiet",percent:0});
  assert.equal(meterValue({peakLevel:0.1,vad:{}}).label,"sound");
  assert.equal(meterValue({peakLevel:0.1,vad:{speechActive:true}}).label,"speech");
  assert.deepEqual(meterValue({peakLevel:2,vad:{},asrQueueDepth:1}),{label:"processing",percent:100});
});
test("external geometry changes preserve dirty subtitle fields", () => {
  const before={subtitle:{fontSize:18,width:640},accepted:[]};
  const edit={...before,subtitle:{fontSize:22,width:640}};
  const external={subtitle:{fontSize:18,width:780},accepted:["en"]};
  assert.deepEqual(rebaseDraft(before,edit,external),{subtitle:{fontSize:22,width:780},accepted:["en"]});
});
test("recents store names only and reorder without mutating or adding process IDs", () => {
  let value;
  Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{getItem:()=>value,setItem:(_,s)=>{value=s}}});
  const items=[{processName:"music"},{processName:"video",applicationId:"new"}];
  remember({processName:"video",applicationId:"old"});
  assert.deepEqual(JSON.parse(value),["video"]);
  assert.equal(orderRecent(items)[0].applicationId,"new");
  assert.equal(items[0].processName,"music");
  delete globalThis.localStorage;
});
test("both languages fit at compact heights and large font sizes", () => {
  for (let height=45;height<=420;height+=5) for(const fontSize of [12,18,40,96]){
    const {rows,rowHeight,gap}=captionLayout([2,2],height,{fontSize,lineHeight:1.4,maxLines:6});
    assert.equal(rows[0].length,2);
    assert.ok(rows.flat().reduce((n,lines)=>n+lines*rowHeight+gap,-gap)<=height);
  }
});
