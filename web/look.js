import * as T from 'three'
import {createAnimeRig} from './humanoit/portrait/anime.js'
import {longHair} from './hair.js'
import {outfit} from './body.js'
const q=new URLSearchParams(location.search),num=(k,d)=>+(q.get(k)??d)
const r=new T.WebGLRenderer({antialias:true,alpha:true,stencil:true,preserveDrawingBuffer:true})
r.setPixelRatio(2);r.setSize(innerWidth,innerHeight);document.body.append(r.domElement)
const scene=new T.Scene(),cam=new T.PerspectiveCamera(num('fov',20),innerWidth/innerHeight,.1,50)
const a=num('yaw',18)*Math.PI/180,d=num('d',6.3),y=num('y',.12);cam.position.set(Math.sin(a)*d,y+.25,Math.cos(a)*d);cam.lookAt(0,y,0)
const rig=createAnimeRig(),her=new T.Group(),head=new T.Group()
head.add(rig.group,longHair({},rig.depth));her.add(head,outfit());scene.add(her)
rig.update({smile:num('smile',.6),browLeft:.25,browRight:.25,lookX:num('lx',0),jawOpen:num('jaw',0),blinkLeft:num('b',0),blinkRight:num('b',0)},undefined,{browDensity:.6,browColor:new T.Color('#4a2530'),creatorLashes:false})
r.render(scene,cam);window.done=true
