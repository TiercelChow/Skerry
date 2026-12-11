import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,writeFile,readFile,rm,access} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {apply, importNativeModels} from '../plugins/skerry-native-model-import.mjs';

test('imports once through native services and preserves existing routes and credentials',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'skerry-model-import-'));
 try{
  const source=join(dir,'private.json'),completed=join(dir,'done.json');
  await writeFile(source,JSON.stringify({providers:[{id:'keep',profile:{apiKeyEnv:'EXISTING'},secret:'never-replace'},{id:'new',profile:{apiKeyEnv:'NEW'},secret:'fictional'}],skipped:[]}));
  const providers={keep:{displayName:'original'}};const credentials=new Map([['EXISTING','original-key']]);const writes=[];
  const ctx={settings:{describe:()=>[{ns:'llm-pi-ai',value:{providers},revision:writes.length}],mutate:async(ns,ops,revision)=>{assert.equal(ns,'llm-pi-ai');assert.equal(revision,writes.length);for(const op of ops){assert.equal(op.op,'set');assert.deepEqual(op.path.slice(0,1),['providers']);providers[op.path[1]]=op.value;}writes.push(ops);}},credentials:{describe:async ref=>({configured:credentials.has(ref)}),set:async(ref,key)=>credentials.set(ref,key)}};
  await importNativeModels(ctx,{source,completed});assert.equal(writes.length,1);assert.equal(providers.keep.displayName,'original');assert.equal(credentials.get('EXISTING'),'original-key');assert.equal(credentials.get('NEW'),'fictional');
  await assert.rejects(access(source));const result=await readFile(completed,'utf8');assert.ok(!result.includes('fictional'));assert.deepEqual(JSON.parse(result).imported,['new']);
  await importNativeModels(ctx,{source,completed});assert.equal(writes.length,1);
 }finally{await rm(dir,{recursive:true,force:true});}
});

test('failed native configuration write preserves input and leaves completion unset',async()=>{
 const dir=await mkdtemp(join(tmpdir(),'skerry-model-import-'));
 try{
  const source=join(dir,'private.json'),completed=join(dir,'done.json');
  await writeFile(source,JSON.stringify({providers:[{id:'new',profile:{apiKeyEnv:'NEW'}}],skipped:[]}));
  const ctx={settings:{describe:()=>[{ns:'llm-pi-ai',value:{providers:{}},revision:0}],mutate:async()=>{throw new Error('native revision conflict')}},credentials:{}};
  await assert.rejects(importNativeModels(ctx,{source,completed}),/native revision conflict/);await access(source);await assert.rejects(access(completed));
 }finally{await rm(dir,{recursive:true,force:true});}
});

test('projected reasoning profiles load through the pinned native adapter without network or model selection', async t => {
 const nativeUrl = new URL('../../data/dsh-native-20261211/npm-cache/_npx/63d4cff42d507497/node_modules/@deepseek-ai/dsh-llm-pi-ai/lib/index.js', import.meta.url)
 try { await access(nativeUrl) } catch { t.skip('Pinned dsh package is not installed in this checkout'); return }
 const native = await import(nativeUrl.href)
 const originalFetch = globalThis.fetch
 let networkRequests = 0
 globalThis.fetch = async () => { networkRequests++; throw new Error('No network is permitted in configuration import validation') }
 try {
  const profiles = {
   'skerry-fixture': {api:'openai-completions',baseURL:'http://127.0.0.1:19992/v1',apiKeyEnv:'IMPORTED_FIXTURE',models:[{id:'fictional',contextWindow:32768,maxTokens:2048}]},
   'skerry-selected-high': {api:'openai-completions',baseURL:'https://example.invalid/v1',apiKeyEnv:'IMPORTED_HIGH',reasoning:'high',models:[{id:'declared-model',reasoningEfforts:{high:'high'}}]},
   'skerry-deepseek-off': {api:'openai-completions',baseURL:'https://api.deepseek.com/v1',apiKeyEnv:'IMPORTED_DEEPSEEK',reasoning:'off',compat:{thinkingFormat:'deepseek',supportsDeveloperRole:false,maxTokensField:'max_tokens'},models:[{id:'deepseek-v4-pro',reasoningEfforts:{off:null,high:'high'}}]},
   'skerry-bailian-off': {api:'openai-completions',baseURL:'https://dashscope.aliyuncs.com/compatible-mode/v1',apiKeyEnv:'IMPORTED_BAILIAN',reasoning:'off',compat:{thinkingFormat:'qwen',supportsDeveloperRole:false,maxTokensField:'max_tokens'},models:[{id:'deepseek-v4-pro',reasoningEfforts:{off:null,high:'high'}}]},
  }
  let registered=[]
  const ctx={
   fiber:{entry:{options:{id:'llm-pi-ai'}}}, inject(){}, on(){return ()=>{}}, get(){return undefined},
   logger:{warn(){},debug(){},error(){}},
   llm:{registerConfigurableProviders(){return {replace(){}}},registerModelDiscovery(){},registerAdapter(routes){registered=[...routes];return {replace(){}}}},
  }
  native.apply(ctx,native.Config({providers:profiles}))
  assert.deepEqual(registered.sort(),Object.keys(profiles).sort())
  assert.equal(networkRequests,0)
 } finally { globalThis.fetch=originalFetch }
})


test('plugin apply returns before Loader settlement and imports only after the real boot boundary', async () => {
 const dir=await mkdtemp(join(tmpdir(),'skerry-model-lifecycle-'))
 try {
  const source=join(dir,'private.json'),completed=join(dir,'done.json')
  await writeFile(source,JSON.stringify({providers:[{id:'new',profile:{apiKeyEnv:'NEW'}}],skipped:[]}))
  let settled=false,settle,changed
  const boundary=new Promise(resolve=>{settle=()=>{settled=true;resolve()}})
  const imported=new Promise(resolve=>{changed=resolve})
  const ctx={root:{loader:{await:()=>boundary}},effect(){},logger:{error(){}},credentials:{},settings:{describe:()=>[{ns:'llm-pi-ai',value:{providers:{}},revision:0}],mutate:async()=>{assert.equal(settled,true);changed()}}}
  assert.equal(apply(ctx,{source,completed}),undefined)
  await assert.rejects(access(completed));settle();await imported
  for(let attempt=0;attempt<100;attempt++){try{await access(completed);break}catch{await new Promise(resolve=>setImmediate(resolve))}}
  await access(completed)
 }finally{await rm(dir,{recursive:true,force:true})}
})

test('post-boot failures are visible and never copy private error text to logs or status', async () => {
 const dir=await mkdtemp(join(tmpdir(),'skerry-model-failure-'))
 try {
  const source=join(dir,'private.json'),completed=join(dir,'done.json')
  await writeFile(source,JSON.stringify({providers:[{id:'new',profile:{apiKeyEnv:'NEW'}}],skipped:[]}))
  const logs=[]
  const ctx={root:{loader:{await:async()=>{}}},effect(){},logger:{error:message=>logs.push(message)},credentials:{},settings:{describe:()=>[{ns:'llm-pi-ai',value:{providers:{}},revision:0}],mutate:async()=>{throw new Error('private-credential-must-not-appear')}}}
  apply(ctx,{source,completed})
  for(let attempt=0;attempt<100;attempt++){try{await access(`${completed}.failed.json`);break}catch{await new Promise(resolve=>setImmediate(resolve))}}
  const status=await readFile(`${completed}.failed.json`,'utf8');assert.equal(JSON.parse(status).code,'NATIVE_MODEL_IMPORT_FAILED');assert.ok(!status.includes('private-credential'));assert.ok(logs.length>0);assert.ok(!logs.join('').includes('private-credential'))
  await access(source);await assert.rejects(access(completed))
 }finally{await rm(dir,{recursive:true,force:true})}
})
