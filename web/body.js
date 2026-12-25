import * as T from 'three'
import {toon,ink,finish} from './toon.js'
// Neck, high-neck knit and an open blazer, down to the waist.
function loft(rings,seg=96,power=2.3){
  const p=[],idx=[],n=[]
  rings.forEach(([y,w,f,b,x=0,tilt=0],r)=>{for(let i=0;i<seg;i++){const a=i/seg*2*Math.PI,s=Math.sin(a),c=Math.cos(a)
    const e=2/power,X=Math.sign(s)*Math.abs(s)**e*w+x,Z=Math.sign(c)*Math.abs(c)**e*(f-b)/2+(f+b)/2
    p.push(X,y+tilt*Math.cos(a),Z)
    if(r<rings.length-1){const A=r*seg+i,B=r*seg+(i+1)%seg;idx.push(A,A+seg,B,B,A+seg,B+seg)}}})
  const g=new T.BufferGeometry();g.setAttribute('position',new T.Float32BufferAttribute(p,3));g.setIndex(idx);return finish(g)
}
function smooth(keys,n=60){const c=keys[0].map((_,k)=>keys.map(r=>r[k])),m=keys.length-1,cr=(a,t)=>{const i=Math.min(m-1,Math.floor(t)),f=t-i,A=a[Math.max(0,i-1)],B=a[i],C=a[i+1],D=a[Math.min(m,i+2)]
    return .5*(2*B+(C-A)*f+(2*A-5*B+4*C-D)*f*f+(3*B-A-3*C+D)*f*f*f)}
  return Array.from({length:n+1},(_,i)=>c.map(a=>cr(a,i/n*m)))}
export function outfit({skin='#e7bbaa',knit='#f6ece4',knitShade='#cdb3bb',coat='#38405f',coatShade='#20233f'}={}){
  const group=new T.Group(),line=ink('#2a1a2c',.0042)
  const add=(g,m,o=true)=>{const a=new T.Mesh(g,m);group.add(a);if(o)group.add(new T.Mesh(g,line))}
  const s=new T.Color(skin),day=s.clone().multiply(new T.Color().setRGB(1.175,1.546,1.586)),dark=s.clone().multiply(new T.Color().setRGB(1.0,.86,.84))
  const neck=toon({color:'#fff',shade:'#fff',body:`color=mix(base,shade,smoothstep(-.20,-.10,vL.y+.02*vL.x));`});neck.uniforms.base.value=day;neck.uniforms.shade.value=dark
  add(loft(smooth([[.16,.15,.10,-.20],[.02,.138,.075,-.205],[-.12,.140,.065,-.21],[-.32,.17,.07,-.24]],24),64,2),neck)
  const rib=`float r=abs(fract(atan(vL.x,vL.z+.07)*15.)-.5);`
  add(loft(smooth([[-.085,.150,.085,-.225,0,-.02],[-.075,.168,.103,-.243,0,-.02],[-.10,.180,.115,-.253,0,-.02],[-.2,.182,.115,-.258,0,-.02],[-.27,.195,.12,-.27,0,-.02],[-.34,.25,.14,-.29]],40),96,2),
    toon({color:knit,shade:knitShade,body:rib+`color*=mix(.93,1.,smoothstep(.08,.2,r));color=mix(color,shade,.6*smoothstep(-.13,-.075,vL.y));`}))
  const torso=smooth([[-.27,.19,.10,-.27],[-.315,.30,.125,-.30],[-.37,.45,.15,-.325],[-.45,.585,.19,-.35],[-.6,.625,.255,-.37],[-.85,.60,.315,-.36],[-1.1,.55,.31,-.33],[-1.4,.50,.25,-.30],[-1.8,.52,.25,-.31]],90)
  const cut=`float e=abs(vL.x)-(.115+.20*smoothstep(-.33,-.62,vL.y)-.17*smoothstep(-.75,-1.45,vL.y));float front=step(-.02,vL.z);`
  add(loft(torso,128,2.35),toon({color:coat,shade:coatShade,uniforms:{knit:{value:new T.Color(knit)},knitS:{value:new T.Color(knitShade)}},decl:'uniform vec3 knit,knitS;',body:cut+`
    float inside=front*(1.-smoothstep(-.002,.002,e));vec3 kn=mix(knitS,knit,smoothstep(.0,.13,nl));
    kn=mix(kn,knitS,.75*smoothstep(-.05,-.03,e));kn*=mix(.965,1.,smoothstep(.08,.2,abs(fract(vL.x*26.)-.5)));
    float lap=.105*smoothstep(-.30,-.62,vL.y)*(1.-smoothstep(-.75,-1.35,vL.y))+.012;
    float notch=smoothstep(.006,.0,abs(vL.y+.60-.35*(e-.05)))*step(.045,e)*step(e,lap);
    vec3 co=mix(color,base*1.22,(1.-smoothstep(lap-.002,lap+.002,e))*front*k);
    float ln=max(smoothstep(.007,.002,abs(e)),smoothstep(.005,.001,abs(e-lap)));ln=max(ln,notch)*front;
    color=mix(co,kn,inside);color=mix(color,vec3(.022,.012,.03),ln*.9);`}))
  for(const q of [-1,1]){
    const arm=smooth([[-.40,.05,-.02,-.14,q*.52],[-.44,.13,.06,-.22,q*.565],[-.54,.18,.10,-.27,q*.61],[-.72,.175,.10,-.27,q*.665],[-1.0,.155,.09,-.25,q*.71],[-1.4,.14,.09,-.23,q*.75],[-1.8,.13,.09,-.22,q*.77]],60)
    add(loft(arm,64,2),toon({color:coat,shade:coatShade}))}
  return group
}
