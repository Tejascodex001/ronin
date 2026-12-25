import * as T from 'three'
import {createAnimeRig} from './humanoit/portrait/anime.js'
import {hair} from './humanoit/portrait/hair.js'
const r=new T.WebGLRenderer({antialias:true,alpha:true,preserveDrawingBuffer:true})
r.setPixelRatio(2);r.setSize(innerWidth,innerHeight);document.body.append(r.domElement)
const scene=new T.Scene(),cam=new T.PerspectiveCamera(22,innerWidth/innerHeight,.1,50)
cam.position.set(1.1,.55,4.2);cam.lookAt(0,.45,0)
scene.add(new T.HemisphereLight(0xffffff,0xbba0a0,2.2));const d=new T.DirectionalLight(0xffffff,2);d.position.set(-1,2,3);scene.add(d)
const rig=createAnimeRig();scene.add(rig.group)
const size=.232,toComb=new T.Matrix4().makeScale(size,size,size).setPosition(0,1.61-.526*size,.01+.014*size)
const holder=new T.Group();toComb.clone().invert().decompose(holder.position,holder.quaternion,holder.scale);rig.group.add(holder)
const f=rig.head.geometry
const h=hair({anchor:f.attributes.position.clone().applyMatrix4(toComb).array,triangles:f.index.array},holder)
h.update({hair:'bun',hairColor:new T.Color('#4a2c2a'),skin:new T.Color('#e7bbaa'),mode:'studio'})
rig.update({smile:.35})
r.render(scene,cam);window.done=true
