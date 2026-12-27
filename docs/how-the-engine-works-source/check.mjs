import { chromium, webkit } from '../../ui/node_modules/@playwright/test/index.mjs';
import fs from 'node:fs';
import { tmpdir } from 'node:os';
const U=new URL('../how-the-engine-works.html',import.meta.url).href, A=JSON.parse(fs.readFileSync(new URL('app.json',import.meta.url)));
const name=process.argv[2]; const b=await {chromium,webkit}[name].launch();
const p=await b.newPage({viewport:{width:1280,height:900},colorScheme:'dark'}); const errs=[],net=[];
p.on('pageerror',e=>errs.push(e.message)); p.on('console',m=>m.type()==='error'&&errs.push(m.text())); p.on('request',r=>/^https?:/.test(r.url())&&net.push(r.url()));
await p.goto(U);
const r=await p.evaluate(A=>{let worst=0,n=0;for(const q of engine.D.P)for(const l of['easy','mid','best'])for(const[bot,plain]of[['natural',false],['unpredictable',true]]){const mine=engine.chances(q,l,{plain}).p,app=A[q.id].c[`${bot}-${l}`];q.m.forEach((m,i)=>{if(m.u!==A[q.id].u[i])throw Error('order');worst=Math.max(worst,Math.abs(mine[i]-app[i]));n++;});}return[n,worst];},A);
console.log(name,'chances compared with the app:',r[0],'largest difference',r[1].toExponential(1));
// every position, level and move: no broken value anywhere
const bad=await p.evaluate(()=>{const out=[];for(const q of document.querySelectorAll('#positions button')){q.click();for(const l of document.querySelectorAll('#levels button')){l.click();const n=engine.D.P.find(x=>x.id===q.dataset.id).m.length;for(let i=0;i<n;i++){document.querySelector(`#strip [data-move="${i}"]`).click();const t=document.querySelector('main').innerText;const m=t.match(/.{0,30}(NaN|undefined|Infinity|null).{0,20}/);if(m)out.push([q.dataset.id,l.dataset.id,i,m[0]]);}}}return out;});
console.log(name,'broken values',bad.length,JSON.stringify(bad.slice(0,3)));
await p.click('#positions button:nth-child(1)'); await p.click('#levels button:nth-child(2)');
await p.click('#many'); const t=await p.evaluate(()=>[document.querySelector('#out').innerText,[...document.querySelectorAll('#moves tbody tr')].map(r=>r.innerText.replace(/\s+/g,' '))]); console.log(name,t[0],'|',t[1].slice(0,3).join(' | '));
await p.click('#one'); console.log(name,await p.innerText('#out'));
await p.locator('#knob').fill('0'); console.log(name,'habit 0:',await p.innerText('#out'),'|',(await p.innerText('#moves tbody tr >> nth=0')).replace(/\s+/g,' ')); await p.click('#back'); console.log(name,'back:',await p.innerText('#knob-is'));
await p.focus('#moves tbody tr:nth-child(2) button'); await p.keyboard.press('Enter'); console.log(name,'keyboard pick:',await p.innerText('#sum-title'),'| focus kept',await p.evaluate(()=>document.activeElement.innerText));
for(const c of ['dark','light']) await Promise.all([320,360,414,768,992,1024,1280,1920].map(async w=>{const q=await b.newPage({viewport:{width:w,height:900},colorScheme:c}); await q.goto(U);
 const o=await q.evaluate(()=>{document.querySelectorAll('details').forEach(d=>d.open=true);return{wide:document.documentElement.scrollWidth-innerWidth,scrolls:[...document.querySelectorAll('.scroll,.formula')].filter(e=>e.scrollWidth>e.clientWidth+1).map(e=>(e.querySelector('table')?.id||e.innerText.slice(0,20))+':'+(e.scrollWidth-e.clientWidth))}});
 if(o.wide>0||o.scrolls.length) console.log(name,c,w,JSON.stringify(o));
 if(name==='chromium'&&[360,1280].includes(w)&&(c==='dark'||w===1280)){ await q.evaluate(()=>document.querySelectorAll('details').forEach(d=>d.open=false)); await q.screenshot({path:`${tmpdir()}/engine-page-${c}-${w}-top.png`}); await q.addStyleTag({content:'.stay{position:static!important}'}); await q.screenshot({path:`${tmpdir()}/engine-page-${c}-${w}-full.png`,fullPage:true}); }
 await q.close();}));
console.log(name,'errors',JSON.stringify(errs),'outside requests',net.length); await b.close();
if(name==='chromium'){const b2=await chromium.launch(); await Promise.all([[1366,640,'low'],[1280,900,'mid'],[1920,1000,'big']].map(async([w,h,n])=>{const q=await b2.newPage({viewport:{width:w,height:h},colorScheme:'dark',reducedMotion:'reduce'}); await q.goto(U); await q.evaluate(()=>document.querySelector('#add').scrollIntoView()); await q.waitForTimeout(700); if(n!=='mid'){await q.click('#positions button:nth-child(3)');await q.evaluate(()=>document.querySelector('#judge').scrollIntoView());await q.waitForTimeout(700);} const r=await q.evaluate(()=>[document.querySelector('.stay').getBoundingClientRect().bottom,innerHeight,document.querySelector('.stay').getBoundingClientRect().top]); console.log(n,'panel from',Math.round(r[2]),'to',Math.round(r[0]),'of',r[1]); await q.screenshot({path:`${tmpdir()}/engine-page-s-${n}.png`});})); await b2.close();}
