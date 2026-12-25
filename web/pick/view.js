import * as T from 'three'
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js'
import {EffectComposer} from 'three/addons/postprocessing/EffectComposer.js'
import {RenderPass} from 'three/addons/postprocessing/RenderPass.js'
import {UnrealBloomPass} from 'three/addons/postprocessing/UnrealBloomPass.js'
import {OutputPass} from 'three/addons/postprocessing/OutputPass.js'
import {scaryEyes} from '../../app/web/eyes.js'
import {studio} from '../modern/skoll.js'
const q=new URLSearchParams(location.search),num=(k,d)=>+(q.get(k)??d)
const r=new T.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});r.setPixelRatio(2);r.setSize(innerWidth,innerHeight);document.body.append(r.domElement)
r.toneMapping=T.ACESFilmicToneMapping;r.toneMappingExposure=num('exp',1)
const s=new T.Scene();s.background=new T.Color('#15171c');s.environment=studio(r);s.environmentIntensity=num('env',1)
const k=new T.DirectionalLight('#fff',1.5);k.position.set(-2,4,4);s.add(k)
new GLTFLoader().load('/file/'+q.get('m')+'.glb',g=>{s.add(g.scene);const b=new T.Box3().setFromObject(g.scene),c=b.getCenter(new T.Vector3()),z=b.getSize(new T.Vector3());console.log(q.get('m'),'size',z.toArray().map(v=>v.toFixed(2)).join(' '))
 if(q.has('list'))g.scene.traverse(o=>{if(o.isMesh){const b=new T.Box3().setFromObject(o);console.log(o.name,o.material.name,b.min.toArray().map(v=>v.toFixed(2)).join(' '),'to',b.max.toArray().map(v=>v.toFixed(2)).join(' '))}})
 const hide=(q.get('hide')||'').split(',').filter(Boolean);g.scene.traverse(o=>{if(o.isMesh&&hide.some(h=>o.name===h||o.material.name===h))o.visible=false})
 if(q.has('dark'))g.scene.traverse(o=>{if(o.isMesh&&(o.material.name==='body_skin'||o.material.name==='shoulder_chest_corner')){o.material.color.set('#17191e');o.material.metalness=.85;o.material.roughness=.3}if(o.isMesh&&/^eyes/.test(o.material.name)){o.material=new T.MeshBasicMaterial({color:new T.Color(2.5,3.2,4)})}})
 const H=z.y*num('part',1);c.y=b.max.y-H*.5-z.y*num('drop',0);c.x+=num('cx',0);const a=num('yaw',25)*Math.PI/180,fov=24,d=Math.max(H,num('fitw',0)*z.x)/2/Math.tan(fov*Math.PI/360)*1.2+z.z*.3
 const cam=new T.PerspectiveCamera(fov,innerWidth/innerHeight,d/100,d*20);cam.position.set(c.x+Math.sin(a)*d,c.y,c.z+Math.cos(a)*d);cam.lookAt(c);
 g.scene.traverse(o=>{if(o.isMesh){const m=o.material;if(q.has('list'))console.log(o.name,m.name,'emissive',m.emissive?.getHexString(),!!m.emissiveMap,m.emissiveIntensity);m.emissiveIntensity=num('glow',1);m.envMapIntensity=1}})
 if(q.has('eyes'))scaryEyes(g.scene,{colour:'#'+q.get('eyes'),core:'#'+(q.get('core')||'ffffff'),power:num('pow',6)})
 if(q.has('hero')){const rim=new T.DirectionalLight('#9fc4ff',4);rim.position.set(3,2,-3);s.add(rim);const cv=document.createElement('canvas');cv.width=cv.height=1024;const x=cv.getContext('2d'),gr=x.createRadialGradient(512,430,20,512,430,700);gr.addColorStop(0,'#4a515d');gr.addColorStop(.55,'#1b1e25');gr.addColorStop(1,'#08090c');x.fillStyle=gr;x.fillRect(0,0,1024,1024);const t=new T.CanvasTexture(cv);t.colorSpace=T.SRGBColorSpace;s.background=t
  const c=new EffectComposer(r,new T.WebGLRenderTarget(innerWidth*2,innerHeight*2,{type:T.HalfFloatType,samples:8}));c.setPixelRatio(2);c.setSize(innerWidth,innerHeight);c.addPass(new RenderPass(s,cam));c.addPass(new UnrealBloomPass(new T.Vector2(innerWidth,innerHeight),.3,.4,1.5));c.addPass(new OutputPass());c.render()}else r.render(s,cam)
 window.done=true},undefined,e=>console.log('load failed',e.message||e))
