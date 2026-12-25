import * as T from 'three'
import {mesh} from './sdf.js'
import * as S from './shape.js'
function finish(o){const m=new T.MeshPhysicalMaterial(o)
  m.onBeforeCompile=s=>{
    s.vertexShader=s.vertexShader.replace('#include <common>','#include <common>\nattribute vec2 info;varying float vA;').replace('#include <begin_vertex>','#include <begin_vertex>\nvA=info.x;')
    s.fragmentShader=s.fragmentShader.replace('#include <common>','#include <common>\nvarying float vA;')
     .replace('#include <opaque_fragment>','outgoingLight*=mix(.06,1.,pow(clamp(vA,0.,1.),1.4));if(!(dot(outgoingLight,vec3(1.))<1e4))outgoingLight=vec3(0.);\n#include <opaque_fragment>')}
  return m}
const LIGHT=[.80,.93,1]
export function createSkoll(h=.0062){
  const group=new T.Group(),lamps=[]
  const titan=finish({color:'#c3c7ce',metalness:1,roughness:.36,clearcoat:.3,clearcoatRoughness:.25}),black=finish({color:'#0b0c0f',metalness:.2,roughness:.24,clearcoat:1,clearcoatRoughness:.06})
  const satin=finish({color:'#15161a',metalness:.6,roughness:.48}),steel=finish({color:'#9da3ad',metalness:1,roughness:.2})
  const lamp=k=>{const m=new T.MeshBasicMaterial();m.userData.k=k;lamps.push(m);return m}
  const part=(f,lo,hi,k,mat,to=group)=>{const m=mesh(f,lo,hi,h*k,S.solid),g=new T.BufferGeometry()
    g.setAttribute('position',new T.BufferAttribute(m.pos,3));g.setAttribute('normal',new T.BufferAttribute(m.nor,3));g.setAttribute('info',new T.BufferAttribute(m.info,2));g.setIndex(new T.BufferAttribute(m.idx,1))
    const o=new T.Mesh(g,mat);o.castShadow=o.receiveShadow=!mat.isMeshBasicMaterial;to.add(o);return o}
  part(S.mask,[0,-.72,-.1],[.66,1.1,.82],1,titan);part(S.shell,[0,-.55,-1],[.70,1.1,.75],1.1,black);part(S.core,[0,-.7,-.95],[.62,1.02,.75],1.6,satin)
  part(S.neck,[0,-1.8,-.75],[.5,-.2,.3],1.6,satin);part(S.collar,[0,-2,-1.1],[1.2,-1.4,.5],1.8,black);part(S.rod,[0,-1.62,-.25],[.48,-.33,.1],1.3,steel)
  const eyes=lamp(5);part(S.eye,[0,-.05,.1],[.5,.32,.75],.6,eyes);part(S.ring,[.5,-.16,-.33],[.66,.22,.07],.8,lamp(2.2))
  const pivot=new T.Group();pivot.position.set(0,.02,-.12);const j=part(S.jaw,[0,-1.1,-.2],[.6,-.1,.78],1,titan,pivot);j.position.set(0,-.02,.12);group.add(pivot)
  // The voice: a bar of light behind the lips.
  const voice=lamp(3),bar=new T.Mesh(new T.CylinderGeometry(.47,.47,.05,48,1,true,-.42,.84),voice);bar.position.set(0,-.60,.06);group.add(bar)
  const spill=new T.PointLight('#cfeaff',0,1.4,2);spill.position.set(0,-.62,.75);group.add(spill)
  return{group,set({jaw=0,power=1}={}){pivot.rotation.x=jaw*.20;for(const m of lamps)m.color.setRGB(...LIGHT).multiplyScalar(m.userData.k*power)
    voice.color.setRGB(...LIGHT).multiplyScalar(3*power*Math.min(1,jaw*3));bar.visible=jaw>.02;spill.intensity=.5*jaw*power}}
}
export function studio(renderer){
  const s=new T.Scene();s.background=new T.Color('#0b0d11');const add=(c,k,p,w,h)=>{const m=new T.Mesh(new T.PlaneGeometry(w,h),new T.MeshBasicMaterial({color:new T.Color(c).multiplyScalar(k),side:T.DoubleSide}));m.position.set(...p);m.lookAt(0,0,0);s.add(m)}
  add('#ffffff',5,[-3.5,5,3],4,2.2);add('#e9f0ff',6,[-6,.6,0],1,7);add('#ffffff',9,[6,1,-2],1,7);add('#ffffff',3,[0,7,-1],2,6);add('#dfe8ff',.55,[2,0,8],7,6);add('#ffffff',1.6,[4.5,-1,4.5],.5,5)
  const g=new T.PMREMGenerator(renderer),t=g.fromScene(s,.01).texture;g.dispose();return t}
