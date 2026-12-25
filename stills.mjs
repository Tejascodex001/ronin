// node stills.mjs out.png  - renders each state on a light and a dark wallpaper
import {chromium} from 'playwright-core';import {build} from 'esbuild';import fs from 'fs'
const b=await build({entryPoints:['app/web/main.js'],bundle:true,format:'iife',write:false,logLevel:'error'})
const d=process.env.HOME+'/Library/Caches/ms-playwright/chromium-1260/',sub=fs.readdirSync(d).find(x=>x.startsWith('chrome')),app=fs.readdirSync(d+sub).find(x=>x.endsWith('.app'))
const br=await chromium.launch({executablePath:`${d}${sub}/${app}/Contents/MacOS/${app.replace('.app','')}`,headless:true,args:['--use-angle=metal','--ignore-gpu-blocklist']})
const css=fs.readFileSync('app/web/index.html','utf8').match(/<style>.*<\/style>/s)[0]
await Promise.all([['idle','#6d8fb5'],['idle&lx=-1&ly=.6','#20242c'],['listening','#20242c'],['working','#6d8fb5'],['speaking','#f2f2f2'],['working&lx=1','#20242c']].map(async([q,bg],i)=>{
 const p=await br.newPage({viewport:{width:+(process.env.W||150),height:+(process.env.H||270)},deviceScaleFactor:+(process.env.S||3)})
 p.on('console',m=>/error|fail/i.test(m.text())&&console.log(q,m.text().slice(0,900)));p.on('pageerror',e=>console.log('ERR',e.message))
 await p.route('http://a.local/**',r=>new URL(r.request().url()).pathname.endsWith('.glb')?r.fulfill({path:'character/cyber-samurai.glb'}):r.fulfill({contentType:'text/html',body:css+`<style>html{background:${bg}}</style><body></body>`}))
 await p.goto('http://a.local/?still='+q);await p.addScriptTag({content:b.outputFiles[0].text});await p.waitForFunction('window.done',null,{timeout:40000});await p.screenshot({path:`shots/st-${i}.png`})}))
await br.close()
