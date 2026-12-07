// Renders build/icon.png (256x256) from assets/icon.svg with Electron: npm run icon
const {app,BrowserWindow}=require('electron');const fs=require('fs');
const [svgPath,out]=process.argv.slice(2).filter(a=>!a.startsWith('--'));
app.whenReady().then(async()=>{
  const svg=fs.readFileSync(svgPath,'utf8').replace('viewBox="0 0 32 32"','viewBox="0 0 32 32" width="256" height="256"');
  const w=new BrowserWindow({width:256,height:256,show:false,frame:false,transparent:true,webPreferences:{offscreen:true}});
  await w.loadURL('data:text/html,'+encodeURIComponent(`<html><body style="margin:0;background:transparent">${svg}</body></html>`));
  await new Promise(r=>setTimeout(r,500));
  const img=await w.webContents.capturePage({x:0,y:0,width:256,height:256});
  fs.writeFileSync(out,img.resize({width:256,height:256}).toPNG());app.exit(0);
});
