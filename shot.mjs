import {chromium} from 'playwright-core'
import {build} from 'esbuild'
import fs from 'fs'
const [entry,out,w=700,h=900,q='']=process.argv.slice(2)
const b=await build({entryPoints:[entry],bundle:true,format:'iife',write:false,logLevel:'error'})
const dir=process.env.HOME+'/Library/Caches/ms-playwright/'
const sub=fs.readdirSync(dir+'chromium-1260').find(x=>x.startsWith('chrome'))
const app=fs.readdirSync(dir+'chromium-1260/'+sub).find(x=>x.endsWith('.app'))
const exe=`${dir}chromium-1260/${sub}/${app}/Contents/MacOS/${app.replace('.app','')}`
const br=await chromium.launch({executablePath:exe,headless:true,args:['--use-angle=metal','--ignore-gpu-blocklist']})
const p=await br.newPage({viewport:{width:+w,height:+h},deviceScaleFactor:2})
p.on('console',m=>console.log('page:',m.text().slice(0,600)));p.on('pageerror',e=>console.log('ERR',e.message))
await p.route('http://app.local/**',r=>r.fulfill({contentType:'text/html',body:'<style>body{margin:0;background:linear-gradient(#f7e3e6,#dcd3ef)}canvas{display:block}</style><body></body>'}))
const D=process.env.GLB||'.';await p.route('http://app.local/file/**',r=>r.fulfill({path:D+'/'+new URL(r.request().url()).pathname.slice(6)}))
await p.goto('http://app.local/?'+q);await p.addScriptTag({content:b.outputFiles[0].text})
await p.waitForFunction('window.done',null,{timeout:40000});await p.screenshot({path:out});await br.close()
