// A practice window for live talk. Its state is written to a file twice a second: that is what counts, not what Ronin says.
const {app,BrowserWindow}=require("electron"),fs=require("fs"),path=require("path");const [page,out,secs]=process.argv.slice(-3)
app.whenReady().then(async()=>{const w=new BrowserWindow({width:1512,height:900,x:0,y:30,title:"Post practice",show:false});await w.loadFile(path.resolve(page));app.setAccessibilitySupportEnabled(true);w.show();w.focus();app.focus({steal:true})
fs.writeFileSync(out+".pid",String(process.pid));setInterval(async()=>{try{fs.writeFileSync(out,await w.webContents.executeJavaScript("state()"))}catch{}},500);setTimeout(()=>app.quit(),secs*1000)})
