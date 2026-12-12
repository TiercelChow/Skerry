// Reproduce the pinned headless client from the official published distribution.
import {readFile,writeFile,mkdir} from 'node:fs/promises';
import {resolve,join} from 'node:path';
import {createHash} from 'node:crypto';
import vm from 'node:vm';
const source=resolve(process.argv[2]);const out=resolve('frontend/src/vendor/dsh');await mkdir(out,{recursive:true});
const sha=data=>createHash('sha256').update(data).digest('hex');const files=[];
async function save(name,body,origin,original){await writeFile(join(out,name),body);files.push({file:name,origin,sourceSha256:sha(original??body),sha256:sha(body)});}
for(const [pkg,name] of [['dsh-client-connection','connection'],['dsh-api-gateway','gateway'],['dsh-typert-registry','registry']]){const p=join(source,pkg,'lib/client.node.js'),body=await readFile(p,'utf8');await save(name+'.js',body,pkg+'/lib/client.node.js');}
const map=JSON.parse(await readFile(join(source,'dsh-web-frontend/dist/assets/index-Ciz7DZxv.js.map'),'utf8'));const i=map.sources.findIndex(s=>s.includes('/packages/client/store/lib/index.js'));if(i<0)throw Error('official store source missing');await save('store.js',map.sourcesContent[i],'dsh-web-frontend sourcemap: '+map.sources[i]);
for(const [pkg,name] of [['dsh-api-session-controller','sessions'],['dsh-client-file-upload','uploads']]){let registration;const raw=await readFile(join(source,pkg,'lib/client.js'),'utf8');vm.runInNewContext(raw,{window:{__ModuleLoader__:{load:value=>{registration=value;}}}});if(!registration?.factory)throw Error('missing factory '+pkg);const body='// Official '+pkg+'@0.2.2-rc.5 factory, unchanged; only export wrapper differs.\nexport default '+registration.factory.toString()+';\n';await save(name+'.js',body,pkg+'/lib/client.js',raw);}
for(const [pkg,name] of [['dsh-api-session-controller','session'],['dsh-user-questions','questions'],['dsh-commands','commands'],['dsh-subagent','subagents'],['dsh-api-workspace-controller','workspace'],['dsh-api-workspace-files','files'],['dsh-client-file-upload','upload'],['dsh-office-kit','office']]){const body=await readFile(join(source,pkg,'lib/typert.remote-client.js'),'utf8');await save(name+'-remote.js',body,pkg+'/lib/typert.remote-client.js');}
await writeFile(join(out,'LICENSE'),await readFile(join(source,'dsh-api-session-controller/LICENSE')));await writeFile(join(out,'manifest.json'),JSON.stringify({version:'0.2.2-rc.5',repository:'https://github.com/deepseek-ai/deepseek-harness',files},null,2)+'\n');
console.log('Vendored '+files.length+' official headless modules; no UI or Agent runtime included.');
