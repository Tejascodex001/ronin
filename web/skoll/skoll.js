import * as T from 'three'
import {mesh} from './sdf.js'
import {mask,jaw,core,horns,solid,hornPath} from './shape.js'
const noise=`
float h31(vec3 p){p=fract(p*.3183099+.1);p*=17.;return fract(p.x*p.y*p.z*(p.x+p.y+p.z));}
float vn(vec3 x){vec3 i=floor(x),f=fract(x);f=f*f*(3.-2.*f);return mix(mix(mix(h31(i),h31(i+vec3(1,0,0)),f.x),mix(h31(i+vec3(0,1,0)),h31(i+vec3(1,1,0)),f.x),f.y),mix(mix(h31(i+vec3(0,0,1)),h31(i+vec3(1,0,1)),f.x),mix(h31(i+vec3(0,1,1)),h31(i+vec3(1,1,1)),f.x),f.y),f.z);}
float fbm(vec3 p){return .5*vn(p)+.28*vn(p*2.1)+.15*vn(p*4.3)+.07*vn(p*9.);}`
function metal({color,rough,wear=1,edge='#cfc6bd',heat=0}){
  const m=new T.MeshPhysicalMaterial({color,metalness:1,roughness:rough,clearcoat:.25,clearcoatRoughness:.3})
  m.onBeforeCompile=s=>{s.uniforms.edgeC={value:new T.Color(edge)};s.uniforms.heat={value:heat}
    s.vertexShader=s.vertexShader.replace('#include <common>','#include <common>\nattribute vec2 info;varying vec2 vI;varying vec3 vO;').replace('#include <begin_vertex>','#include <begin_vertex>\nvI=info;vO=position;')
    s.fragmentShader=s.fragmentShader.replace('#include <common>',`#include <common>\nuniform vec3 edgeC;uniform float heat;varying vec2 vI;varying vec3 vO;${noise}`)
     .replace('#include <roughnessmap_fragment>',`#include <roughnessmap_fragment>
      float n1=fbm(vO*5.),n2=vn(vO*vec3(140.,16.,60.)),n3=fbm(vO*26.);
      float worn=smoothstep(.35,1.5,vI.y+1.1*(n3-.5))*${wear.toFixed(2)};
      diffuseColor.rgb*=mix(.72,1.15,n1);diffuseColor.rgb=mix(diffuseColor.rgb,edgeC,worn*.75);
      float occ=pow(vI.x,1.5);
      roughnessFactor=clamp(roughnessFactor+.30*(n1-.5)+.10*(n2-.5)-.12*worn+.25*(1.-occ),.12,1.);`)
     .replace('#include <opaque_fragment>','outgoingLight*=mix(.10,1.,occ);if(!(dot(outgoingLight,vec3(1.))<1e4))outgoingLight=vec3(0.);\n#include <opaque_fragment>')}
  return m}
const ember=(k=1)=>new T.MeshBasicMaterial({color:new T.Color(1,.22,.035).multiplyScalar(k),toneMapped:true})
function solidMesh(f,lo,hi,h,mat){const g=new T.BufferGeometry(),m=mesh(f,lo,hi,h,solid)
  g.setAttribute('position',new T.BufferAttribute(m.pos,3));g.setAttribute('normal',new T.BufferAttribute(m.nor,3));g.setAttribute('info',new T.BufferAttribute(m.info,2));g.setIndex(new T.BufferAttribute(m.idx,1));return new T.Mesh(g,mat)}
export function createSkoll(h=.0085){
  const group=new T.Group(),plate=metal({color:'#8b8f9b',rough:.33}),dark=metal({color:'#17171b',rough:.6,wear:.25}),horn=metal({color:'#3a3942',rough:.32,edge:'#b98a63'})
  group.add(solidMesh(mask,[0,-.75,-1.05],[.8,1.2,.95],h,plate),solidMesh(core,[0,-.45,-1],[.75,1.1,.85],h*1.4,dark),solidMesh(horns,[0,.2,-.45],[1.3,2.0,.3],h*1.15,horn))
  const pivot=new T.Group();pivot.position.set(0,-.10,-.06);const j=solidMesh(jaw,[0,-1.15,-.2],[.62,-.05,.85],h,plate);j.position.set(0,.10,.06);pivot.add(j);group.add(pivot)
  // Eyes: narrow burning slits deep under the brow.
  const eyes=[],eyeMat=new T.ShaderMaterial({uniforms:{power:{value:1}},vertexShader:'varying vec2 u;void main(){u=uv*2.-1.;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}',
    fragmentShader:`uniform float power;varying vec2 u;void main(){float y=u.y/(1.-.75*u.x*u.x+.001);float a=smoothstep(1.,.5,abs(y))*smoothstep(1.,.86,abs(u.x));float c=smoothstep(.55,.0,length(vec2(u.x*.9+.1,y*.6)));
      vec3 k=mix(vec3(1.6,.16,.015),vec3(6.,2.6,.8),c*.9)*power;gl_FragColor=vec4(k*a,a);
      #include <tonemapping_fragment>
      #include <colorspace_fragment>
    }`,transparent:true,side:T.DoubleSide})
  for(const s of [-1,1]){const g=new T.PlaneGeometry(.29,.075,24,2),p=g.attributes.position;for(let i=0;i<p.count;i++)p.setZ(i,-.5*p.getX(i)*s*1.1-.6*p.getX(i)**2)
    const e=new T.Mesh(g,eyeMat);e.position.set(s*.262,.022,.545);e.rotation.z=s*.40;eyes.push(e);group.add(e)}
  // Furnace behind the teeth.
  const fire=new T.Mesh(new T.SphereGeometry(1,40,28),new T.ShaderMaterial({uniforms:{power:{value:1}},vertexShader:'varying vec3 p;void main(){p=position;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}',
    fragmentShader:`uniform float power;varying vec3 p;${noise}void main(){float n=fbm(p*4.);vec3 c=mix(vec3(1.2,.09,.01),vec3(4.2,1.35,.25),smoothstep(.35,.75,n+.25*p.z-.1))*power;gl_FragColor=vec4(c,1.);
      #include <tonemapping_fragment>
      #include <colorspace_fragment>
    }`}));fire.scale.set(.215,.17,.34);fire.position.set(0,-.53,.13);group.add(fire)
  const glow=new T.PointLight('#ff4a10',1.6,1.3,2);glow.position.set(0,-.60,.95);group.add(glow)
  for(const s of [-1,1]){const l=new T.PointLight('#ff4a10',.35,.6,2);l.position.set(s*.27,.0,.72);group.add(l)}
  // Ear cores.
  for(const s of [-1,1]){const c=new T.Mesh(new T.CylinderGeometry(.045,.045,.02,32),ember(2.4));c.rotation.z=Math.PI/2;c.position.set(s*.585,.02,-.06);group.add(c)}
  // Severed neck: vertebrae and torn cables, still hot at the ends.
  const cable=metal({color:'#2b2b31',rough:.45,wear:0});const give=g=>{const n=g.attributes.position.count,a=new Float32Array(n*2);for(let i=0;i<n;i++)a[2*i]=1;g.setAttribute('info',new T.BufferAttribute(a,2));return g}
  for(let i=0;i<6;i++){const r=.185-.02*i,v=new T.Mesh(give(new T.CylinderGeometry(r,r*.82,.085,8,1)),i%2?cable:plate);v.position.set(0,-.40-.125*i,-.24-.018*i*i*.6);v.rotation.set(.08*i,Math.PI/8,0);group.add(v)
    const d=new T.Mesh(give(new T.CylinderGeometry(r*.6,r*.6,.05,24)),cable);d.position.set(0,-.46-.125*i,-.245-.018*i*i*.6);group.add(d)}
  let q=11;const rnd=()=>(q=(q*16807)%2147483647)/2147483647
  for(let i=0;i<16;i++){const a=i/16*6.283+.2,r=.21+.05*rnd(),L=.55+.55*rnd(),x=Math.sin(a)*r,z=Math.cos(a)*r*.8-.24,pts=[new T.Vector3(x,-.28,z),new T.Vector3(x*1.12,-.55,z),new T.Vector3(x*(.85+.5*rnd()),-.55-L*.5,z-.05),new T.Vector3(x*(.5+1.1*rnd()),-.5-L,z-.1*rnd())]
    const t=new T.Mesh(give(new T.TubeGeometry(new T.CatmullRomCurve3(pts),40,.013+.014*rnd(),10)),cable);group.add(t)
    if(i%2===0){const e=new T.Mesh(new T.SphereGeometry(.016,12,8),ember(4));e.position.copy(pts[3]);group.add(e)}}
  // A hot line inside each crescent.
  for(const s of [-1,1]){const c=new T.Vector3(0,1.0,-.1),pts=hornPath.slice(3,-3).map(([x,y,z,r])=>{const v=new T.Vector3(x,y,z),d=c.clone().sub(v).setZ(0).normalize();v.addScaledVector(d,r*.93);v.x*=s;return v})
    group.add(new T.Mesh(new T.TubeGeometry(new T.CatmullRomCurve3(pts),90,.0055,8),ember(3)))}
  return{group,set({jaw:a=0,power=1}={}){pivot.rotation.x=a*.34;eyeMat.uniforms.power.value=power;fire.material.uniforms.power.value=.55+.6*power*(.5+a);glow.intensity=(.35+1.6*a)*power}}
}
export function studio(renderer){
  const s=new T.Scene();s.background=new T.Color('#05060a');const add=(c,k,p,w,h)=>{const m=new T.Mesh(new T.PlaneGeometry(w,h),new T.MeshBasicMaterial({color:new T.Color(c).multiplyScalar(k),side:T.DoubleSide}));m.position.set(...p);m.lookAt(0,0,0);s.add(m)}
  add('#dbe4ff',11,[-4,4,5],3.4,2.6);add('#aebfff',9,[-6,.5,1],1.1,6);add('#c9d4ff',1.5,[1,1,8],5,5);add('#ff7a3a',10,[6,1.5,-2.5],1.4,6);add('#ffffff',3,[1.5,7,-1],5,1);add('#8fa2d8',1.6,[4,1,6],.6,5);add('#ff3a10',2.2,[0,-6,2],5,2)
  const g=new T.PMREMGenerator(renderer),t=g.fromScene(s,.015).texture;g.dispose();return t}
