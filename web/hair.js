import * as T from 'three'
import {toon,ink,finish} from './toon.js'
const {sin,cos,PI,abs,min,max,pow}=Math
const mix=(a,b,t)=>a+(b-a)*t,ss=(a,b,x)=>{x=min(1,max(0,(x-a)/(b-a)));return x*x*(3-2*x)}
let seed=7;const rnd=()=>{seed=(seed*16807)%2147483647;return seed/2147483647}
const C=new T.Vector3(0,.545,0),R=new T.Vector3(.40,.475,.455)
// Direction on the skull: azimuth 0 faces front, polar 0 is the crown.
const skull=(az,pol,lift=0)=>new T.Vector3(sin(pol)*sin(az)*(R.x+lift),cos(pol)*(R.y+lift),sin(pol)*cos(az)*(R.z+lift)).add(C)
const outward=p=>{const d=p.clone().sub(C);d.y=max(d.y,0)*1.0;return d.divide(new T.Vector3(R.x,R.y,R.z)).normalize()}

// A tapered lock: lens-shaped section swept down a curve.
function lock(out,points,{width,thick=.35,tip=.02,root=.55,steps=40,id=rnd(),belly=.4}){
  const curve=new T.CatmullRomCurve3(points,false,'centripetal'),k=8,base=out.p.length/3
  for(let i=0;i<=steps;i++){
    const u=i/steps,p=curve.getPoint(u),t=curve.getTangent(u),n=outward(p)
    n.addScaledVector(t,-n.dot(t)).normalize();const b=new T.Vector3().crossVectors(t,n).normalize()
    const w=width*(u<belly?mix(root,1,ss(0,belly,u)):mix(tip,1,pow(1-ss(belly,1.04,u),.8)))
    for(let j=0;j<k;j++){
      const a=j/k*2*PI,c=cos(a),s=sin(a),h=s*(s>0?thick:.45*thick)
      const q=p.clone().addScaledVector(b,c*w).addScaledVector(n,h*w)
      out.p.push(q.x,q.y,q.z)
      const m=n.clone().multiplyScalar(1).addScaledVector(b,c*.42).normalize();out.n.push(m.x,m.y,m.z)
      out.t.push(t.x,t.y,t.z);out.s.push(id*40+c*.5,u)
      if(i<steps){const A=base+i*k+j,B=base+i*k+(j+1)%k;out.i.push(A,A+k,B,B,A+k,B+k)}
    }
  }
}
const bag=()=>({p:[],n:[],t:[],s:[],i:[]})
function geo(o){const g=new T.BufferGeometry();g.setAttribute('position',new T.Float32BufferAttribute(o.p,3));g.setIndex(o.i);return finish(g,o.n,o.t,o.s)}

export function longHair({color='#6b3a3f',shade='#3b1d2c',tip='#b06a6e',shine='#ffd9cf'}={},depth){
  const group=new T.Group(),back=bag(),front=bag(),fringe=bag()
  const partX=.07,partAz=.0
  // From the part, over the skull to azimuth az, then falling freely.
  function fall(az,{end,lift=.03,wave=.03,phase=rnd()*6,spread=1,startPol=.12,forward=0,pull=0}){
    const pts=[],s=Math.sign(az)||1
    for(let i=0;i<=6;i++){const f=i/6
      const p=skull(az*mix(.75,1,f),mix(startPol,PI*.52,f),lift+.025*sin(f*PI));p.x+=partX*(1-f)*(1-f);pts.push(p)}
    const q=pts.at(-1),n=9
    for(let i=1;i<=n;i++){const f=i/n,y=mix(q.y,end,f),amp=wave*ss(.1,.7,f)
      const o=1+.16*ss(.1,.55,f)*spread-pull*ss(0,.6,f)
      pts.push(new T.Vector3(q.x*o+s*amp*sin(phase+f*7.5),y,q.z*(1+.05*f)+forward*ss(.15,.75,f)+amp*.7*cos(phase+f*7.5)))}
    return pts}
  for(let layer=0;layer<3;layer++)for(let i=0;i<19;i++){
    const f=(i+.5*(layer%2))/18,az=mix(1.62,2*PI-1.62,min(1,f)),a=az>PI?az-2*PI:az
    lock(back,fall(a,{end:-1.3-.18*rnd()+layer*.1,lift:.012+layer*.022,wave:.035+.02*rnd(),spread:.7}),{width:.088+.02*rnd(),steps:54,belly:.55,thick:.3})}
  // Lengths that come over the shoulders and frame the face.
  for(const s of [-1,1])for(let i=0;i<7;i++){const f=i/6
    lock(front,fall(s*mix(1.12,1.72,f),{end:mix(-.72,-1.15,f)-.1*rnd(),lift:.045-.012*f,wave:.032+.012*rnd(),phase:1.2+f*1.6,forward:mix(.03,.33,f),spread:.45,startPol:.1}),
      {width:mix(.052,.085,f),steps:54,belly:.45,thick:.38})}
  // Curtain fringe, parted a little to one side and opening over the brows.
  const F=(x0,x1,y1,w,o={})=>{const pts=[],n=8,x00=partX+x0*.25
    for(let i=0;i<=n;i++){const f=i/n,y=mix(1.0,y1,pow(f,1.12)),x=mix(x00,x1,pow(f,o.curve??1.25))+(o.flick??0)*ss(.6,1,f)
      const e=max(.02,1-pow((x)/(R.x+.03),2)-pow(max(0,y-C.y)/(R.y+.035),2));pts.push(new T.Vector3(x,y,Math.sqrt(e)*(R.z+.03)+(o.z??0)+.012*sin(f*PI)))}
    lock(fringe,pts,{width:w,steps:36,belly:.42,root:.45,thick:.26,tip:.01})}
  F(-.55,-.345,.33,.062,{flick:-.02});F(-.5,-.31,.44,.07);F(-.42,-.25,.53,.07);F(-.3,-.175,.575,.062,{curve:1.5});F(-.18,-.09,.60,.052,{curve:1.6});F(-.08,-.015,.62,.036,{curve:1.6,z:.008})
  F(.55,.355,.33,.062,{flick:.02});F(.5,.325,.45,.066);F(.38,.275,.54,.064);F(.26,.21,.59,.052,{curve:1.5});F(.12,.14,.625,.036,{curve:1.5,z:.008})
  F(-.3,-.225,.50,.016,{z:.014});F(.4,.25,.50,.014,{z:.014})

  // Close cap so no scalp shows between locks.
  const cap=new T.SphereGeometry(1,72,48),q=cap.attributes.position
  for(let i=0;i<q.count;i++){const v=new T.Vector3().fromBufferAttribute(q,i),f=v.z
    const line=mix(-.55,.52,ss(-.15,.55,f));if(v.y<line){const m=Math.sqrt(max(0,1-line*line)/max(1e-5,1-v.y*v.y));v.set(v.x*m,line,v.z*m);if(f>-.15)v.multiplyScalar(.93)}
    v.multiply(new T.Vector3(R.x+.012,R.y+.012,R.z+.004)).add(C);q.setXYZ(i,v.x,v.y,v.z)}
  finish(cap)
  const mat=toon({color,shade,uniforms:{tip:{value:new T.Color(tip)},shine:{value:new T.Color(shine)}},decl:'uniform vec3 tip,shine;',body:`
    float strand=noise(vS.x*9.)*.6+noise(vS.x*23.)*.4;
    vec3 up=mix(base,tip,smoothstep(.1,-1.15,vL.y)*.85);vec3 low=mix(shade,tip*.5,smoothstep(.1,-1.2,vL.y)*.5);
    float kk=smoothstep(-.02,.13,nl-.12+(strand-.5)*.42);
    color=mix(low,up,kk);
    color*=mix(.90,1.05,strand);
    // Halo of light across the crown.
    vec3 H=normalize(L+V*1.2);float th=dot(normalize(vT),H);float ring=vL.y-(.80+.018*sin(vS.x*31.)+(strand-.5)*.07);
    float halo=smoothstep(.034,.012,abs(ring))*smoothstep(.05,.45,n.z);
    color=mix(color,mix(up,shine,.62),halo*.8);
    float sheen=smoothstep(.992,.999,sqrt(max(0.,1.-th*th)))*step(vL.y,.45)*smoothstep(.45,.7,strand);
    color=mix(color,mix(up,shine,.4),sheen*.45);
    float rim=pow(1.-max(0.,n.z),3.);color+=shine*.10*rim*step(0.,nl+.4);`})
  const capMat=toon({color:shade,shade}),line=ink('#2a1220',.0036)
  const add=(g,m)=>{const a=new T.Mesh(g,m);a.frustumCulled=false;group.add(a);return a}
  add(cap,capMat);for(const o of [back,front,fringe]){const g=geo(o);add(g,mat);add(g,line)}
  // The fringe's painted shadow: same shapes, lowered and pressed to the face.
  const g=new T.BufferGeometry(),p=fringe.p.slice()
  for(let i=0;i<p.length;i+=3){p[i]+=.012;p[i+1]-=.036;const y=min(.97,max(.05,p[i+1]));p[i+2]=abs(p[i])<.34?depth(p[i],y)+.0035:-1}
  g.setAttribute('position',new T.Float32BufferAttribute(p,3));g.setIndex(fringe.i)
  const sh=add(g,new T.MeshBasicMaterial({color:'#e2b3bb',blending:T.MultiplyBlending,premultipliedAlpha:true,transparent:true,depthWrite:false,side:T.DoubleSide,toneMapped:false,stencilWrite:true,stencilRef:1,stencilFunc:T.NotEqualStencilFunc,stencilZPass:T.ReplaceStencilOp}))
  sh.renderOrder=-1
  return group
}
